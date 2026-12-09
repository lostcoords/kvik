/* Kernels (KVIK-61): a JS function whose code fits a numeric subset runs as machine code.

   kvik.c includes this file after quickjs.c, so the internals of QuickJS are plain C structs here. JS_CallInternal
   calls kvik_kernel_call for each call of a bytecode function (patches/0001-kernel-hooks.patch). After a few calls,
   the function is translated from its bytecode into the IR of kop.h and compiled by jit.c with SLJIT. Later calls run
   the machine code when the guards hold: the argument kinds, the captured variables (read at each entry), and the
   Math functions it calls. Anything else, and every function outside the subset, runs in the interpreter as before.

   The subset: numbers and booleans, Float32Array, Int32Array, and Float64Array elements read as `a[i] ?? constant`
   and written as `a[i] = v`, Math functions, `.fill(v)` of a typed array, loops, calls to other functions of the
   subset (inlined), and captured variables that hold numbers, typed arrays, or functions, read but not written. No
   objects, strings, closures, exceptions, or `this`.

   KVIK_KERNELS=0 turns kernels off. KVIK_KERNEL_LOG=1 prints each decision to stderr. */

#include "kop.h"

#define KK_MAX_STACK 64
#define KK_MAX_ARRAYS 32
#define KK_MAX_DEPTH 4
#define KK_MAX_LOCALS 256
#define KK_MAX_CAPS 64
#define KK_MAX_MATH 16
#define KK_MAX_PARAMS 16

enum { KS_COUNTING = 0, KS_READY = 1, KS_NEVER = 2 };

typedef enum { V_NUM, V_ARR, V_MATH, V_MATHFN, V_FILL, V_FUNC, V_CMP, V_UNDEF } vkind;

/* A value on the stack of the translation. */
typedef struct {
    vkind k;
    uint16_t r;     /* V_NUM: register; V_ARR, V_FILL: array slot; V_FUNC: the capture that holds it */
    uint8_t isbool; /* V_NUM */
    uint8_t cond;   /* V_CMP: ca <cond> cb */
    uint16_t ca, cb;
    JSObject *obj;  /* V_MATHFN, V_FUNC */
} sv;

/* A captured variable that each entry reads: from the var_refs of the called function (src < 0) or of a function
   that an earlier capture holds. */
typedef struct {
    int src;
    uint16_t idx;
    uint8_t kind;          /* V_NUM, V_ARR, V_FUNC */
    uint16_t r;            /* V_NUM: register; V_ARR: array slot */
    JSFunctionBytecode *b; /* V_FUNC: the code that was inlined; the kernel holds it */
} kcap;

/* A property that a guard reads: object, shape, and slot, re-found when the shape changes. */
typedef struct {
    JSObject *obj;
    JSAtom atom;
    JSShape *shape;
    uint32_t idx;
    JSObject *expect;
} kprop;

typedef struct kkernel {
    kfn fn;
    void *code;
    double *regs;
    karr arrays[KK_MAX_ARRAYS];
    JSObject *arrobj[KK_MAX_ARRAYS]; /* the arrays of this entry */
    uint16_t arr_cls[KK_MAX_ARRAYS];
    uint32_t fills; /* the slots whose fill the code calls */
    JSAtom fill;
    int nparams;
    uint8_t param_kind[KK_MAX_PARAMS];
    uint16_t param_r[KK_MAX_PARAMS]; /* register or array slot */
    kcap caps[KK_MAX_CAPS];
    int ncaps;
    kprop props[KK_MAX_MATH];
    int nprops;
    int ret_undef;
    uint32_t hits, misses;
} kkernel;

/* The translation of one function. */
typedef struct {
    JSContext *ctx;
    kop *ops;
    int nops, capops;
    int nregs, capregs;
    uint8_t *livein; /* 1: read at entry (parameter or capture), 2: constant */
    double *constv;
    JSObject *arrobj[KK_MAX_ARRAYS];
    karr arrs[KK_MAX_ARRAYS];
    uint8_t arr_type[KK_MAX_ARRAYS];
    uint16_t arr_cls[KK_MAX_ARRAYS];
    int narr;
    uint32_t fills;
    JSAtom fill;
    kcap caps[KK_MAX_CAPS];
    int ncaps;
    kprop props[KK_MAX_MATH];
    int nprops;
    char err[200];
} T;

typedef struct {
    int op;
    int pos;
} patch;

/* The state at a jump target: the stack, and the locals that hold a value on every path into it. */
typedef struct {
    int n;
    sv st[KK_MAX_STACK];
    uint8_t def[KK_MAX_LOCALS];
} kstate;

typedef struct {
    JSFunctionBytecode *b;
    JSVarRef **var_refs;
    int src; /* the capture that holds this function, or -1 */
    sv args[KK_MAX_PARAMS];
    int argc;
    uint16_t loc[KK_MAX_LOCALS];
    uint8_t def[KK_MAX_LOCALS];  /* the local holds a value on this path */
    uint8_t kind[KK_MAX_LOCALS]; /* 0: not written yet, 1: number, 2: boolean */
    int *posmap;
    kstate **snap;
    uint8_t *head; /* the target of a backward jump */
    patch *patches;
    int npatches;
    int depth;
    int inl;
    uint16_t ret;
    int *rets;
    int nrets;
    int void_ret, value_ret; /* returns undefined, returns a value */
} F;

static int kk_enabled = -1;
static int kk_log;
static int kk_threshold = 2;
/* A function with no loop pays the entry of a kernel at each call: below this many ops, the interpreter wins. */
static int kk_min_ops = 24;

static int kk_fail(T *t, const char *msg, int arg)
{
    if (!t->err[0])
        snprintf(t->err, sizeof t->err, msg, arg);
    return -1;
}

static uint16_t kk_reg(T *t)
{
    if (t->nregs == t->capregs) {
        t->capregs = t->capregs ? t->capregs * 2 : 256;
        t->livein = realloc(t->livein, t->capregs);
        t->constv = realloc(t->constv, t->capregs * sizeof(double));
    }
    t->livein[t->nregs] = 0;
    t->constv[t->nregs] = 0;
    return (uint16_t)t->nregs++;
}

static uint16_t kk_const(T *t, double v)
{
    for (int r = 0; r < t->nregs; r++)
        if (t->livein[r] == 2 && !memcmp(&t->constv[r], &v, 8))
            return (uint16_t)r;
    uint16_t r = kk_reg(t);
    t->livein[r] = 2;
    t->constv[r] = v;
    return r;
}

static int kk_emit(T *t, kop o)
{
    if (t->nops == t->capops) {
        t->capops = t->capops ? t->capops * 2 : 256;
        t->ops = realloc(t->ops, t->capops * sizeof(kop));
    }
    t->ops[t->nops] = o;
    return t->nops++;
}

static kop kk_op(uint32_t kind, uint16_t d, uint16_t a, uint16_t b)
{
    return (kop){.kind = kind, .d = d, .a = a, .b = b};
}

static sv kk_num(uint16_t r)
{
    return (sv){.k = V_NUM, .r = r};
}

/* A number: from an int or a float64 value. */
static int kk_number(JSValueConst v, double *d)
{
    int tag = JS_VALUE_GET_TAG(v);
    if (tag == JS_TAG_INT)
        *d = JS_VALUE_GET_INT(v);
    else if (JS_TAG_IS_FLOAT64(tag))
        *d = JS_VALUE_GET_FLOAT64(v);
    else
        return 0;
    return 1;
}

static int kk_array_type(JSObject *p)
{
    switch (p->class_id) {
    case JS_CLASS_FLOAT32_ARRAY: return KA_F32;
    case JS_CLASS_INT32_ARRAY: return KA_I32;
    case JS_CLASS_FLOAT64_ARRAY: return KA_F64;
    default: return -1;
    }
}

/* A typed array: v when it is one of the subset, else NULL. */
static JSObject *kk_array(JSValueConst v)
{
    return JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT && kk_array_type(JS_VALUE_GET_OBJ(v)) >= 0 ? JS_VALUE_GET_OBJ(v) : NULL;
}

/* A new array slot. Two sources never share one: they may hold different arrays at a later entry. */
static int kk_slot(T *t, JSObject *p)
{
    if (t->narr == KK_MAX_ARRAYS)
        return -1;
    t->arrobj[t->narr] = p;
    t->arrs[t->narr] = (karr){p->u.array.u.float_ptr, p->u.array.count};
    t->arr_type[t->narr] = (uint8_t)kk_array_type(p);
    t->arr_cls[t->narr] = p->class_id;
    return t->narr++;
}

/* A captured variable: read at each entry. Reading the same variable twice gives the same capture. */
static int kk_capture(T *t, F *f, int idx, sv *out)
{
    JSValue v = *f->var_refs[idx]->pvalue;
    int i = 0;
    while (i < t->ncaps && !(t->caps[i].src == f->src && t->caps[i].idx == idx))
        i++;
    if (i == t->ncaps) {
        if (t->ncaps == KK_MAX_CAPS)
            return kk_fail(t, "too many captured variables", 0);
        kcap c = {.src = f->src, .idx = (uint16_t)idx};
        JSObject *p = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
        double d;
        if (kk_number(v, &d)) {
            c.kind = V_NUM;
            c.r = kk_reg(t);
            t->livein[c.r] = 1;
        } else if (kk_array(v)) {
            int s = kk_slot(t, p);
            if (s < 0)
                return kk_fail(t, "too many arrays", 0);
            c.kind = V_ARR;
            c.r = (uint16_t)s;
        } else if (p && p->class_id == JS_CLASS_BYTECODE_FUNCTION) {
            c.kind = V_FUNC;
            c.b = p->u.func.function_bytecode;
        } else {
            return kk_fail(t, "a captured variable outside the subset (tag %d)", JS_VALUE_GET_TAG(v));
        }
        t->caps[t->ncaps++] = c;
    }
    kcap *c = &t->caps[i];
    if (c->kind == V_NUM)
        *out = kk_num(c->r);
    else if (c->kind == V_ARR)
        *out = (sv){.k = V_ARR, .r = c->r};
    else
        *out = (sv){.k = V_FUNC, .r = (uint16_t)i, .obj = JS_VALUE_GET_OBJ(v)};
    return 0;
}

/* The own data property obj[atom], or NULL. A lazy (autoinit) property is created first: that runs no JS. */
static JSShapeProperty *kk_own(T *t, JSObject *obj, JSAtom atom, JSProperty **pr)
{
    JSShapeProperty *prs = find_own_property(pr, obj, atom);
    if (prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_AUTOINIT) {
        JSValue v = JS_GetProperty(t->ctx, JS_MKPTR(JS_TAG_OBJECT, obj), atom);
        if (JS_IsException(v)) {
            JS_FreeValue(t->ctx, JS_GetException(t->ctx));
            return NULL;
        }
        JS_FreeValue(t->ctx, v);
        prs = find_own_property(pr, obj, atom);
    }
    return prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_NORMAL ? prs : NULL;
}

/* A guard on obj[atom] holding the object that it holds now. */
static int kk_prop(T *t, JSObject *obj, JSAtom atom, JSObject **out)
{
    JSProperty *pr;
    if (!kk_own(t, obj, atom, &pr) || JS_VALUE_GET_TAG(pr->u.value) != JS_TAG_OBJECT)
        return kk_fail(t, "a Math binding that is not a plain property holding an object", 0);
    *out = JS_VALUE_GET_OBJ(pr->u.value);
    for (int i = 0; i < t->nprops; i++)
        if (t->props[i].obj == obj && t->props[i].atom == atom)
            return 0;
    if (t->nprops == KK_MAX_MATH)
        return kk_fail(t, "too many Math functions", 0);
    t->props[t->nprops++] = (kprop){obj, atom, obj->shape, (uint32_t)(pr - obj->prop), *out};
    return 0;
}

/* a.fill is the fill of typed arrays, and calling it does not throw. Runs no JS. */
static int kk_fill_ok(JSObject *a, JSAtom fill)
{
    if (typed_array_is_oob(a))
        return 0;
    for (JSObject *o = a; o; o = o->shape->proto) {
        /* a proxy or another object with exotic lookups; fast arrays are exotic only for their elements */
        if (o->is_exotic && !o->fast_array)
            return 0;
        JSProperty *pr;
        JSShapeProperty *prs = find_own_property(&pr, o, fill);
        if (!prs)
            continue;
        JSValue v = pr->u.value;
        return (prs->flags & JS_PROP_TMASK) == JS_PROP_NORMAL && JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT &&
               JS_VALUE_GET_OBJ(v)->class_id == JS_CLASS_C_FUNCTION &&
               JS_VALUE_GET_OBJ(v)->u.cfunc.c_function.generic == js_typed_array_fill;
    }
    return 0;
}

/* d = a <cond> b, as 0 or 1. */
static void kk_bool(T *t, sv c, uint16_t d)
{
    uint16_t zero = kk_const(t, 0), one = kk_const(t, 1);
    kk_emit(t, kk_op(K_MOV, d, zero, 0));
    kop o = kk_op(K_JNOT, 0, c.ca, c.cb);
    o.c = c.cond;
    o.t = (uint32_t)t->nops + 2;
    kk_emit(t, o);
    kk_emit(t, kk_op(K_MOV, d, one, 0));
}

/* Before a write to register r: the stack values that read r get a copy, so they keep the old value. */
static void kk_unalias(T *t, sv *st, int n, uint16_t r)
{
    int copy = -1;
    for (int i = 0; i < n; i++) {
        sv *v = &st[i];
        int num = v->k == V_NUM && v->r == r, cmp = v->k == V_CMP && (v->ca == r || v->cb == r);
        if (!num && !cmp)
            continue;
        if (copy < 0) {
            copy = kk_reg(t);
            kk_emit(t, kk_op(K_MOV, (uint16_t)copy, r, 0));
        }
        if (num)
            v->r = (uint16_t)copy;
        if (cmp && v->ca == r)
            v->ca = (uint16_t)copy;
        if (cmp && v->cb == r)
            v->cb = (uint16_t)copy;
    }
}

/* Control flows to pos with the stack st[0..n). The first path in fixes the registers of the stack there, and a later
   one moves its values into them. A jump back to a loop head must keep every local that the head assumes. */
static int kk_flow(T *t, F *f, int pos, sv *st, int n)
{
    kstate *s = f->snap[pos];
    if (f->posmap[pos] >= 0) {
        if (!s || n)
            return kk_fail(t, "a backward jump with a stack, at %d", pos);
        for (int i = 0; i < f->b->var_count; i++)
            if (s->def[i] && !f->def[i])
                return kk_fail(t, "a loop that leaves a local without a value, at %d", pos);
        return 0;
    }
    int first = !s;
    if (first) {
        s = f->snap[pos] = malloc(sizeof *s);
        s->n = n;
        memcpy(s->def, f->def, sizeof s->def);
    } else if (s->n != n) {
        return kk_fail(t, "stack depth differs at %d", pos);
    } else {
        for (int i = 0; i < f->b->var_count; i++)
            s->def[i] &= f->def[i];
    }
    for (int i = 0; i < n; i++) {
        sv v = st[i], *want = &s->st[i];
        if (v.k == V_NUM || v.k == V_CMP) {
            /* A comparison that meets another value becomes a boolean in a register. */
            int isbool = v.k == V_CMP || v.isbool;
            if (first)
                *want = (sv){.k = V_NUM, .r = kk_reg(t), .isbool = (uint8_t)isbool};
            else if (want->k != V_NUM || want->isbool != isbool)
                return kk_fail(t, "a boolean and a number meet at %d", pos);
            if (v.k == V_CMP)
                kk_bool(t, v, want->r);
            else if (want->r != v.r)
                kk_emit(t, kk_op(K_MOV, want->r, v.r, 0));
        } else if (first) {
            *want = v;
        } else if (want->k != v.k || want->r != v.r || want->obj != v.obj) {
            return kk_fail(t, "two different values meet at %d", pos);
        }
    }
    return 0;
}

static void kk_jump(T *t, F *f, kop o, int pos)
{
    if (f->posmap[pos] >= 0) {
        o.t = (uint32_t)f->posmap[pos];
        kk_emit(t, o);
        return;
    }
    int at = kk_emit(t, o);
    f->patches = realloc(f->patches, (f->npatches + 1) * sizeof(patch));
    f->patches[f->npatches++] = (patch){at, pos};
}

/* A conditional jump. The moves into the registers of the target run on both branches, which is harmless: every
   path into the target writes them again. */
static int kk_cond(T *t, F *f, int when_false, sv c, int pos, sv *st, int n)
{
    kop o;
    if (c.k == V_CMP) {
        o = kk_op(K_JNOT, 0, c.ca, c.cb);
        o.c = c.cond;
    } else if (c.k == V_NUM) {
        o = kk_op(K_JFALSE, 0, c.r, 0);
    } else {
        return kk_fail(t, "a condition that is not a number, at %d", pos);
    }
    if (kk_flow(t, f, pos, st, n))
        return -1;
    if (when_false) {
        kk_jump(t, f, o, pos);
    } else {
        int skip = kk_emit(t, o);
        kk_jump(t, f, kk_op(K_JMP, 0, 0, 0), pos);
        t->ops[skip].t = (uint32_t)t->nops;
    }
    return 0;
}

static void kk_fill_f32(const karr *a, double v)
{
    float x = (float)v;
    for (size_t i = 0; i < a->len; i++)
        a->ptr[i] = x;
}

static void kk_fill_i32(const karr *a, double v)
{
    int32_t x;
    if (!isfinite(v))
        x = 0;
    else {
        double m = fmod(trunc(v), 4294967296.0);
        if (m < 0)
            m += 4294967296.0;
        x = (int32_t)(uint32_t)m;
    }
    for (size_t i = 0; i < a->len; i++)
        ((int32_t *)a->ptr)[i] = x;
}

static void kk_fill_f64(const karr *a, double v)
{
    for (size_t i = 0; i < a->len; i++)
        ((double *)a->ptr)[i] = v;
}

/* A Math method call, by the C function that Math holds, not by its name. */
static int kk_math(T *t, JSObject *fobj, sv *a, int n, sv *out)
{
    if (fobj->class_id != JS_CLASS_C_FUNCTION)
        return kk_fail(t, "a Math method that is not a C function", 0);
    for (int i = 0; i < n; i++)
        if (a[i].k != V_NUM)
            return kk_fail(t, "a Math argument that is not a number", 0);
    JSCFunctionType cf = fobj->u.cfunc.c_function;
    int proto = fobj->u.cfunc.cproto;
    uint16_t d;
    if (cf.generic_magic == js_math_min_max) {
        int is_max = fobj->u.cfunc.magic;
        d = n ? a[0].r : kk_const(t, is_max ? -INFINITY : INFINITY);
        for (int i = 1; i < n; i++) {
            uint16_t r = kk_reg(t);
            kk_emit(t, kk_op(is_max ? K_MAX : K_MIN, r, d, a[i].r));
            d = r;
        }
    } else if (cf.generic == js_math_imul && n == 2) {
        d = kk_reg(t);
        kk_emit(t, kk_op(K_IMUL, d, a[0].r, a[1].r));
    } else if (cf.generic == js_math_hypot && n >= 2) {
        d = a[0].r;
        for (int i = 1; i < n; i++) {
            uint16_t r = kk_reg(t);
            kop o = kk_op(K_CALL2, r, d, a[i].r);
            o.fn = (void *)hypot;
            kk_emit(t, o);
            d = r;
        }
    } else if (proto == JS_CFUNC_f_f && n == 1) {
        d = kk_reg(t);
        kop o = kk_op(cf.f_f == js_math_fabs ? K_ABS : K_CALL1, d, a[0].r, 0);
        o.fn = (void *)cf.f_f;
        kk_emit(t, o);
    } else if (proto == JS_CFUNC_f_f_f && n == 2) {
        d = kk_reg(t);
        kop o = kk_op(K_CALL2, d, a[0].r, a[1].r);
        o.fn = (void *)cf.f_f_f;
        kk_emit(t, o);
    } else {
        return kk_fail(t, "a Math method with %d arguments outside the subset", n);
    }
    *out = kk_num(d);
    return 0;
}

/* The target of the jump at pos, or -1 when it is not a jump. */
static int kk_target(const uint8_t *code, int pos)
{
    const uint8_t *a = code + pos + 1;
    switch (code[pos]) {
    case OP_if_false: case OP_if_true: case OP_goto: return pos + 1 + (int32_t)get_u32(a);
    case OP_goto16: return pos + 1 + (int16_t)get_u16(a);
    case OP_if_false8: case OP_if_true8: case OP_goto8: return pos + 1 + (int8_t)a[0];
    default: return -1;
    }
}

/* The local of get_loc, put_loc, set_loc, and their short forms. */
static int kk_loc(int op, const uint8_t *arg)
{
    if (op >= OP_get_loc0 && op <= OP_get_loc3)
        return op - OP_get_loc0;
    if (op >= OP_put_loc0 && op <= OP_put_loc3)
        return op - OP_put_loc0;
    if (op >= OP_set_loc0 && op <= OP_set_loc3)
        return op - OP_set_loc0;
    if (op == OP_get_loc8 || op == OP_put_loc8 || op == OP_set_loc8)
        return arg[0];
    return get_u16(arg);
}

/* The push of a number constant at p: 1 with *out set, or 0 when the opcode is not one. */
static int kk_push_num(T *t, JSFunctionBytecode *b, const uint8_t *p, sv *out)
{
    const uint8_t *a = p + 1;
    double v;
    switch (*p) {
    case OP_push_minus1: case OP_push_0: case OP_push_1: case OP_push_2: case OP_push_3:
    case OP_push_4: case OP_push_5: case OP_push_6: case OP_push_7:
        v = *p - OP_push_0;
        break;
    case OP_push_i8: v = (int8_t)a[0]; break;
    case OP_push_i16: v = (int16_t)get_u16(a); break;
    case OP_push_i32: v = (int32_t)get_u32(a); break;
    case OP_push_const8: case OP_push_const:
        if (!kk_number(b->cpool[*p == OP_push_const8 ? a[0] : get_u32(a)], &v))
            return 0;
        break;
    default: return 0;
    }
    *out = kk_num(kk_const(t, v));
    return 1;
}

static int kk_translate(T *t, JSObject *fn, int src, sv *args, int argc, int depth, uint16_t *ret, int *ret_void);

static int kk_body(T *t, F *f)
{
    JSFunctionBytecode *b = f->b;
    const uint8_t *code = b->byte_code_buf;
    int len = b->byte_code_len;
    sv st[KK_MAX_STACK];
    int sp = 0;
    int dead = 0;
#define PUSH(v) do { if (sp == KK_MAX_STACK) return kk_fail(t, "stack overflow", 0); st[sp++] = (v); } while (0)
#define POP() (sp > 0 ? st[--sp] : (sv){.k = V_UNDEF})

    for (int pos = 0; pos < len;) {
        if (!dead && (f->snap[pos] || f->head[pos]) && kk_flow(t, f, pos, st, sp))
            return -1;
        if (f->snap[pos]) {
            sp = f->snap[pos]->n;
            memcpy(st, f->snap[pos]->st, sp * sizeof(sv));
            memcpy(f->def, f->snap[pos]->def, sizeof f->def);
            dead = 0;
        }
        int op = code[pos];
        int size = short_opcode_info(op).size;
        const uint8_t *arg = code + pos + 1;
        if (dead) {
            pos += size;
            continue;
        }
        f->posmap[pos] = t->nops;
        int next = pos + size;
        switch (op) {
        case OP_push_minus1: case OP_push_0: case OP_push_1: case OP_push_2: case OP_push_3:
        case OP_push_4: case OP_push_5: case OP_push_6: case OP_push_7:
        case OP_push_i8: case OP_push_i16: case OP_push_i32: case OP_push_const8: case OP_push_const: {
            sv v;
            if (!kk_push_num(t, b, code + pos, &v))
                return kk_fail(t, "a constant that is not a number, at %d", pos);
            PUSH(v);
            break;
        }
        case OP_push_true: case OP_push_false: {
            sv v = kk_num(kk_const(t, op == OP_push_true));
            v.isbool = 1;
            PUSH(v);
            break;
        }
        case OP_undefined: PUSH(((sv){.k = V_UNDEF})); break;

        case OP_set_loc_uninitialized: f->def[get_u16(arg)] = 0; break;
        case OP_get_loc: case OP_get_loc_check: case OP_get_loc8:
        case OP_get_loc0: case OP_get_loc1: case OP_get_loc2: case OP_get_loc3: {
            int idx = kk_loc(op, arg);
            /* undefined, or a ReferenceError before the initialization */
            if (!f->def[idx])
                return kk_fail(t, "a local read before its assignment, at %d", pos);
            sv v = kk_num(f->loc[idx]);
            v.isbool = f->kind[idx] == 2;
            PUSH(v);
            break;
        }
        case OP_put_loc: case OP_put_loc_check: case OP_put_loc8: case OP_set_loc: case OP_set_loc8:
        case OP_put_loc0: case OP_put_loc1: case OP_put_loc2: case OP_put_loc3:
        case OP_set_loc0: case OP_set_loc1: case OP_set_loc2: case OP_set_loc3: {
            int idx = kk_loc(op, arg);
            sv v = POP();
            if (v.k != V_NUM)
                return kk_fail(t, "a local that is not a number, at %d", pos);
            if (op == OP_put_loc_check && !f->def[idx])
                return kk_fail(t, "a write before the initialization, at %d", pos);
            int kind = v.isbool ? 2 : 1;
            if (f->kind[idx] && f->kind[idx] != kind)
                return kk_fail(t, "a local that holds booleans and numbers, at %d", pos);
            f->kind[idx] = (uint8_t)kind;
            f->def[idx] = 1;
            kk_unalias(t, st, sp, f->loc[idx]);
            if (v.r != f->loc[idx])
                kk_emit(t, kk_op(K_MOV, f->loc[idx], v.r, 0));
            v.r = f->loc[idx];
            if (op == OP_set_loc || op == OP_set_loc8 || (op >= OP_set_loc0 && op <= OP_set_loc3))
                PUSH(v);
            break;
        }
        case OP_get_arg: case OP_get_arg0: case OP_get_arg1: case OP_get_arg2: case OP_get_arg3: {
            int idx = op == OP_get_arg ? get_u16(arg) : op - OP_get_arg0;
            if (idx >= f->argc)
                return kk_fail(t, "a missing argument %d", idx);
            PUSH(f->args[idx]);
            break;
        }

        case OP_get_var_ref: case OP_get_var_ref_check:
        case OP_get_var_ref0: case OP_get_var_ref1: case OP_get_var_ref2: case OP_get_var_ref3: {
            int idx = (op >= OP_get_var_ref0 && op <= OP_get_var_ref3) ? op - OP_get_var_ref0 : get_u16(arg);
            sv s;
            if (kk_capture(t, f, idx, &s))
                return -1;
            PUSH(s);
            break;
        }
        case OP_get_var: {
            JSAtom atom = get_u32(arg);
            char name[16];
            JS_AtomGetStr(t->ctx, name, sizeof name, atom);
            if (atom == JS_ATOM_Math) {
                PUSH(((sv){.k = V_MATH}));
            } else if (!strcmp(name, "Infinity") || !strcmp(name, "NaN")) {
                /* read-only properties of the global object */
                PUSH(kk_num(kk_const(t, name[0] == 'N' ? NAN : INFINITY)));
            } else {
                return kk_fail(t, "a global other than Math, Infinity, and NaN, at %d", pos);
            }
            break;
        }
        case OP_get_field: case OP_get_field2: {
            JSAtom atom = get_u32(arg);
            sv o = POP(), s;
            if (o.k == V_MATH) {
                JSObject *math;
                JSProperty *pr;
                JSShapeProperty *prs;
                if (kk_prop(t, JS_VALUE_GET_OBJ(t->ctx->global_obj), JS_ATOM_Math, &math))
                    return -1;
                if (!(prs = kk_own(t, math, atom, &pr)))
                    return kk_fail(t, "a Math property outside the subset, at %d", pos);
                double d;
                if (JS_VALUE_GET_TAG(pr->u.value) == JS_TAG_OBJECT) {
                    JSObject *fobj;
                    if (kk_prop(t, math, atom, &fobj))
                        return -1;
                    s = (sv){.k = V_MATHFN, .obj = fobj};
                } else if (kk_number(pr->u.value, &d) && !(prs->flags & (JS_PROP_WRITABLE | JS_PROP_CONFIGURABLE))) {
                    /* Math.PI and the other constants cannot change */
                    s = kk_num(kk_const(t, d));
                } else {
                    return kk_fail(t, "a Math property outside the subset, at %d", pos);
                }
            } else if (o.k == V_ARR && op == OP_get_field2) {
                /* a.fill: kk_fill_ok checks the lookup at each entry */
                if (!kk_fill_ok(t->arrobj[o.r], atom))
                    return kk_fail(t, "an array method other than fill, at %d", pos);
                t->fill = atom;
                t->fills |= 1u << o.r;
                s = (sv){.k = V_FILL, .r = o.r};
            } else {
                return kk_fail(t, "a property read outside the subset, at %d", pos);
            }
            if (op == OP_get_field2)
                PUSH(o);
            PUSH(s);
            break;
        }

        case OP_drop: POP(); break;
        case OP_dup: { sv v = st[sp - 1]; PUSH(v); break; }

        case OP_add: case OP_sub: case OP_mul: case OP_div: case OP_pow: case OP_mod:
        case OP_and: case OP_or: case OP_shl: case OP_xor: case OP_sar: case OP_shr: {
            sv y = POP(), x = POP();
            if (x.k != V_NUM || y.k != V_NUM)
                return kk_fail(t, "arithmetic on a value that is not a number, at %d", pos);
            uint16_t d = kk_reg(t);
            kop o;
            switch (op) {
            case OP_add: o = kk_op(K_ADD, d, x.r, y.r); break;
            case OP_sub: o = kk_op(K_SUB, d, x.r, y.r); break;
            case OP_mul: o = kk_op(K_MUL, d, x.r, y.r); break;
            case OP_div: o = kk_op(K_DIV, d, x.r, y.r); break;
            case OP_pow: o = kk_op(K_CALL2, d, x.r, y.r); o.fn = (void *)js_math_pow; break;
            case OP_mod: o = kk_op(K_CALL2, d, x.r, y.r); o.fn = (void *)fmod; break;
            case OP_xor: o = kk_op(K_XOR, d, x.r, y.r); break;
            case OP_sar: o = kk_op(K_SAR, d, x.r, y.r); break;
            case OP_shr: o = kk_op(K_SHR, d, x.r, y.r); break;
            case OP_and: o = kk_op(K_AND, d, x.r, y.r); break;
            case OP_or: o = kk_op(K_OR, d, x.r, y.r); break;
            default: o = kk_op(K_SHL, d, x.r, y.r); break;
            }
            kk_emit(t, o);
            PUSH(kk_num(d));
            break;
        }
        case OP_neg: {
            sv x = POP();
            if (x.k != V_NUM)
                return kk_fail(t, "neg of a value that is not a number", 0);
            uint16_t d = kk_reg(t);
            kk_emit(t, kk_op(K_NEG, d, x.r, 0));
            PUSH(kk_num(d));
            break;
        }
        case OP_post_inc: case OP_inc: {
            sv x = POP();
            /* x++ gives ToNumber(x): a boolean stays in the interpreter */
            if (x.k != V_NUM || x.isbool)
                return kk_fail(t, "++ of a value that is not a number", 0);
            uint16_t d = kk_reg(t);
            kk_emit(t, kk_op(K_ADD, d, x.r, kk_const(t, 1)));
            if (op == OP_post_inc)
                PUSH(x);
            PUSH(kk_num(d));
            break;
        }
        case OP_lt: case OP_lte: case OP_gt: case OP_gte:
        case OP_eq: case OP_neq: case OP_strict_eq: case OP_strict_neq: {
            sv y = POP(), x = POP();
            if (x.k != V_NUM || y.k != V_NUM)
                return kk_fail(t, "a comparison of a value that is not a number", 0);
            /* true === 1 is false: a strict comparison of a boolean and a number stays in the interpreter */
            if ((op == OP_strict_eq || op == OP_strict_neq) && x.isbool != y.isbool)
                return kk_fail(t, "a strict comparison of a boolean and a number, at %d", pos);
            uint8_t cond = op == OP_lt ? KC_LT : op == OP_lte ? KC_LE : op == OP_gt ? KC_GT : op == OP_gte ? KC_GE
                         : (op == OP_eq || op == OP_strict_eq) ? KC_EQ : KC_NE;
            PUSH(((sv){.k = V_CMP, .ca = x.r, .cb = y.r, .cond = cond}));
            break;
        }

        case OP_if_false: case OP_if_false8: case OP_if_true: case OP_if_true8: {
            sv c = POP();
            if (kk_cond(t, f, op == OP_if_false || op == OP_if_false8, c, kk_target(code, pos), st, sp))
                return -1;
            break;
        }
        case OP_goto: case OP_goto8: case OP_goto16: {
            int target = kk_target(code, pos);
            if (kk_flow(t, f, target, st, sp))
                return -1;
            kk_jump(t, f, kk_op(K_JMP, 0, 0, 0), target);
            dead = 1;
            break;
        }

        case OP_get_array_el: {
            sv i = POP(), a = POP();
            if (a.k != V_ARR || i.k != V_NUM)
                return kk_fail(t, "an element read outside the subset, at %d", pos);
            /* Only `a[i] ?? <constant>`: dup, is_undefined_or_null, if_false L, drop, push, L: */
            int p = next, l = -1;
            sv dflt;
            if (code[p] == OP_dup && code[p + 1] == OP_is_undefined_or_null &&
                (code[p + 2] == OP_if_false || code[p + 2] == OP_if_false8)) {
                l = kk_target(code, p + 2);
                p += 2 + short_opcode_info(code[p + 2]).size;
            }
            if (l < 0 || code[p] != OP_drop || !kk_push_num(t, b, code + p + 1, &dflt) ||
                p + 1 + short_opcode_info(code[p + 1]).size != l)
                return kk_fail(t, "an element read without a constant ?? default, at %d", pos);
            uint16_t d = kk_reg(t);
            kop o = kk_op(K_LOADI, d, i.r, dflt.r);
            o.c = a.r;
            kk_emit(t, o);
            PUSH(kk_num(d));
            next = l;
            break;
        }
        case OP_put_array_el: {
            sv v = POP(), i = POP(), a = POP();
            if (a.k != V_ARR || i.k != V_NUM || v.k != V_NUM)
                return kk_fail(t, "an element write outside the subset, at %d", pos);
            kop o = kk_op(K_STOREI, 0, i.r, v.r);
            o.c = a.r;
            kk_emit(t, o);
            break;
        }

        case OP_call_method: case OP_tail_call_method: {
            int n = get_u16(arg);
            if (sp < n + 2)
                return kk_fail(t, "a call with a short stack", 0);
            sv *a = &st[sp - n];
            sv fnv = st[sp - n - 1];
            sv res;
            if (fnv.k == V_MATHFN) {
                if (kk_math(t, fnv.obj, a, n, &res))
                    return -1;
            } else if (fnv.k == V_FILL && n == 1 && a[0].k == V_NUM) {
                kop o = kk_op(K_FILL, 0, a[0].r, 0);
                o.c = fnv.r;
                uint8_t ty = t->arr_type[fnv.r];
                o.fn = ty == KA_F32 ? (void *)kk_fill_f32 : ty == KA_I32 ? (void *)kk_fill_i32 : (void *)kk_fill_f64;
                kk_emit(t, o);
                res = (sv){.k = V_ARR, .r = fnv.r};
            } else {
                return kk_fail(t, "a method call outside the subset, at %d", pos);
            }
            sp -= n + 2;
            PUSH(res);
            if (op == OP_tail_call_method)
                goto do_return;
            break;
        }
        case OP_call: case OP_tail_call: case OP_call0: case OP_call1: case OP_call2: case OP_call3: {
            int n = (op == OP_call || op == OP_tail_call) ? get_u16(arg) : op - OP_call0;
            if (sp < n + 1)
                return kk_fail(t, "a call with a short stack", 0);
            sv fnv = st[sp - n - 1];
            if (fnv.k != V_FUNC)
                return kk_fail(t, "a call of a value that is not a captured JS function, at %d", pos);
            uint16_t r;
            int rvoid;
            if (kk_translate(t, fnv.obj, fnv.r, &st[sp - n], n, f->depth + 1, &r, &rvoid))
                return -1;
            sp -= n + 1;
            /* a call that returns undefined: only a statement may use it */
            PUSH(rvoid ? (sv){.k = V_UNDEF} : kk_num(r));
            if (op == OP_tail_call)
                goto do_return;
            break;
        }
        case OP_return:
        do_return: {
            sv v = POP();
            if (v.k != V_NUM || v.isbool)
                return kk_fail(t, "a return of a value that is not a number", 0);
            f->value_ret = 1;
            if (f->inl) {
                kk_emit(t, kk_op(K_MOV, f->ret, v.r, 0));
                int j = kk_emit(t, kk_op(K_JMP, 0, 0, 0));
                f->rets = realloc(f->rets, (f->nrets + 1) * sizeof(int));
                f->rets[f->nrets++] = j;
            } else {
                kk_emit(t, kk_op(K_RET, 0, v.r, 0));
            }
            dead = 1;
            break;
        }
        case OP_return_undef:
            f->void_ret = 1;
            if (f->inl) {
                int j = kk_emit(t, kk_op(K_JMP, 0, 0, 0));
                f->rets = realloc(f->rets, (f->nrets + 1) * sizeof(int));
                f->rets[f->nrets++] = j;
            } else {
                kk_emit(t, kk_op(K_RET, 0, kk_const(t, NAN), 0));
            }
            dead = 1;
            break;
        default:
            return kk_fail(t, "opcode %d is outside the subset", op);
        }
        pos = next;
    }
    if (!dead)
        return kk_fail(t, "the end of the code without a return", 0);
#undef PUSH
#undef POP
    return 0;
}

/* Translate fn into t. An inlined function (ret set) leaves its result in *ret; *ret_void says it returns undefined. */
static int kk_translate(T *t, JSObject *fn, int src, sv *args, int argc, int depth, uint16_t *ret, int *ret_void)
{
    if (depth > KK_MAX_DEPTH)
        return kk_fail(t, "inlining deeper than %d", KK_MAX_DEPTH);
    JSFunctionBytecode *b = fn->u.func.function_bytecode;
    if (b->func_kind != JS_FUNC_NORMAL)
        return kk_fail(t, "a generator or async function", 0);
    if (b->var_count > KK_MAX_LOCALS || argc > KK_MAX_PARAMS)
        return kk_fail(t, "too many locals", 0);
    if (b->arg_count > argc)
        return kk_fail(t, "a call with fewer arguments than parameters", 0);
    int len = b->byte_code_len;
    F f;
    memset(&f, 0, sizeof f);
    f.b = b;
    f.var_refs = fn->u.func.var_refs;
    f.src = src;
    f.argc = argc;
    f.depth = depth;
    memcpy(f.args, args, argc * sizeof(sv));
    for (int i = 0; i < b->var_count; i++)
        f.loc[i] = kk_reg(t);
    f.posmap = malloc((len + 1) * sizeof(int));
    for (int i = 0; i <= len; i++)
        f.posmap[i] = -1;
    f.snap = calloc(len + 1, sizeof(kstate *));
    f.head = calloc(len + 1, 1);
    for (int pos = 0; pos < len; pos += short_opcode_info(b->byte_code_buf[pos]).size) {
        int target = kk_target(b->byte_code_buf, pos);
        if (target >= 0 && target <= pos)
            f.head[target] = 1;
    }
    if (ret) {
        f.inl = 1;
        f.ret = kk_reg(t);
    }
    int r = kk_body(t, &f);
    if (r == 0) {
        for (int i = 0; i < f.npatches; i++) {
            int target = f.posmap[f.patches[i].pos];
            if (target < 0)
                r = kk_fail(t, "a jump to %d that the translation never reached", f.patches[i].pos);
            t->ops[f.patches[i].op].t = (uint32_t)target;
        }
        for (int i = 0; i < f.nrets; i++)
            t->ops[f.rets[i]].t = (uint32_t)t->nops;
        if (f.void_ret && f.value_ret)
            r = kk_fail(t, "a function that returns both undefined and a value", 0);
        if (ret)
            *ret = f.ret;
        *ret_void = f.void_ret;
    }
    for (int i = 0; i <= len; i++)
        free(f.snap[i]);
    free(f.snap);
    free(f.head);
    free(f.posmap);
    free(f.patches);
    free(f.rets);
    return r;
}

/* The name and place of a function, for the log. */
static void kk_where(JSContext *ctx, JSFunctionBytecode *b, char *out, size_t n)
{
    char name[64], file[128];
    JS_AtomGetStr(ctx, name, sizeof name, b->func_name);
    if (b->filename != JS_ATOM_NULL)
        JS_AtomGetStr(ctx, file, sizeof file, b->filename);
    else
        strcpy(file, "?");
    snprintf(out, n, "%s (%s:%d)", name[0] ? name : "<anonymous>", file, b->line_num);
}

/* Compile `p` for the arguments of this call. On failure, *err says why. */
static kkernel *kk_compile(JSContext *ctx, JSObject *p, int argc, JSValueConst *argv, char *err, size_t errn)
{
    JSFunctionBytecode *b = p->u.func.function_bytecode;
    int nparams = b->arg_count, ret_void;
    sv args[KK_MAX_PARAMS];
    kkernel *k = NULL;
    T t;
    memset(&t, 0, sizeof t);
    t.ctx = ctx;
    if (nparams > KK_MAX_PARAMS || argc < nparams) {
        kk_fail(&t, argc < nparams ? "a call with fewer arguments than parameters" : "too many parameters", 0);
        goto out;
    }
    for (int i = 0; i < nparams; i++) {
        double d;
        JSObject *a = kk_array(argv[i]);
        if (kk_number(argv[i], &d)) {
            args[i] = kk_num(kk_reg(&t));
            t.livein[args[i].r] = 1;
        } else if (a) {
            args[i] = (sv){.k = V_ARR, .r = (uint16_t)kk_slot(&t, a)}; /* nparams < KK_MAX_ARRAYS */
        } else {
            kk_fail(&t, "argument %d is not a number or a typed array", i);
            goto out;
        }
    }
    if (kk_translate(&t, p, -1, args, nparams, 0, NULL, &ret_void))
        goto out;
    int loop = 0;
    for (int i = 0; i < t.nops; i++) {
        uint32_t kd = t.ops[i].kind;
        if ((kd == K_JMP || kd == K_JNOT || kd == K_JFALSE) && t.ops[i].t <= (uint32_t)i)
            loop = 1;
    }
    if (!loop && t.nops < kk_min_ops) {
        kk_fail(&t, "%d ops and no loop: too small to pay for the entry of a kernel", t.nops);
        goto out;
    }
    void *code = NULL;
    kfn fn = kjit_compile(t.ops, t.nops, t.nregs, t.livein, t.arr_type, &code);
    if (!fn) {
        kk_fail(&t, "the JIT could not allocate executable memory", 0);
        goto out;
    }
    k = calloc(1, sizeof *k);
    k->fn = fn;
    k->code = code;
    k->regs = calloc(t.nregs + 1, sizeof(double));
    for (int i = 0; i < t.nregs; i++)
        if (t.livein[i] == 2)
            k->regs[i] = t.constv[i];
    memcpy(k->arrays, t.arrs, sizeof t.arrs);
    memcpy(k->arr_cls, t.arr_cls, sizeof t.arr_cls);
    k->fills = t.fills;
    k->fill = t.fills ? JS_DupAtom(ctx, t.fill) : JS_ATOM_NULL;
    k->nparams = nparams;
    for (int i = 0; i < nparams; i++) {
        k->param_kind[i] = (uint8_t)args[i].k;
        k->param_r[i] = args[i].r;
    }
    memcpy(k->caps, t.caps, t.ncaps * sizeof(kcap));
    k->ncaps = t.ncaps;
    for (int i = 0; i < t.ncaps; i++)
        if (t.caps[i].kind == V_FUNC)
            JS_DupValue(ctx, JS_MKPTR(JS_TAG_FUNCTION_BYTECODE, t.caps[i].b));
    memcpy(k->props, t.props, t.nprops * sizeof(kprop));
    k->nprops = t.nprops;
    k->ret_undef = ret_void;
    if (kk_log) {
        char where[256];
        kk_where(ctx, b, where, sizeof where);
        fprintf(stderr, "kvik kernel: compiled %s: %d ops, %d registers, %d captures\n", where, t.nops, t.nregs,
                t.ncaps);
    }
out:
    if (!k)
        snprintf(err, errn, "%s", t.err);
    free(t.ops);
    free(t.livein);
    free(t.constv);
    return k;
}

/* A property guard: the slot still holds the object, re-found when the shape changed. */
static int kk_prop_ok(kprop *g)
{
    if (g->obj->shape != g->shape) {
        JSProperty *pr;
        JSShapeProperty *prs = find_own_property(&pr, g->obj, g->atom);
        if (!prs || (prs->flags & JS_PROP_TMASK) != JS_PROP_NORMAL)
            return 0;
        g->shape = g->obj->shape;
        g->idx = (uint32_t)(pr - g->obj->prop);
    }
    JSValue v = g->obj->prop[g->idx].u.value;
    return JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT && JS_VALUE_GET_OBJ(v) == g->expect;
}

/* Array slot s takes v when v is a typed array of the class that the code was compiled for. */
static int kk_take_array(kkernel *k, int s, JSValueConst v)
{
    if (JS_VALUE_GET_TAG(v) != JS_TAG_OBJECT || JS_VALUE_GET_OBJ(v)->class_id != k->arr_cls[s])
        return 0;
    JSObject *a = JS_VALUE_GET_OBJ(v);
    k->arrays[s] = (karr){a->u.array.u.float_ptr, a->u.array.count};
    k->arrobj[s] = a;
    return 1;
}

/* Run the kernel of `b` when the guards hold. Returns 1 with `*ret` set when it ran. */
static int kk_enter(kkernel *k, JSObject *p, int argc, JSValueConst *argv, JSValue *ret)
{
    if (argc < k->nparams)
        return 0;
    double *regs = k->regs;
    for (int i = 0; i < k->nparams; i++) {
        if (k->param_kind[i] == V_NUM ? !kk_number(argv[i], &regs[k->param_r[i]])
                                      : !kk_take_array(k, k->param_r[i], argv[i]))
            return 0;
    }
    /* The captures, in order: a function capture comes before the captures of its body. */
    JSVarRef **srcs[KK_MAX_CAPS];
    for (int i = 0; i < k->ncaps; i++) {
        kcap *c = &k->caps[i];
        JSVarRef **vr = c->src < 0 ? p->u.func.var_refs : srcs[c->src];
        JSValue v = *vr[c->idx]->pvalue;
        if (c->kind == V_NUM) {
            if (!kk_number(v, &regs[c->r]))
                return 0;
        } else if (c->kind == V_ARR) {
            if (!kk_take_array(k, c->r, v))
                return 0;
        } else {
            /* Any closure of the inlined code: its captures are read through its own var_refs. */
            JSObject *fo = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
            if (!fo || fo->class_id != JS_CLASS_BYTECODE_FUNCTION || fo->u.func.function_bytecode != c->b)
                return 0;
            srcs[i] = fo->u.func.var_refs;
        }
    }
    for (int s = 0; s < KK_MAX_ARRAYS; s++)
        if ((k->fills >> s & 1) && !kk_fill_ok(k->arrobj[s], k->fill))
            return 0;
    for (int i = 0; i < k->nprops; i++)
        if (!kk_prop_ok(&k->props[i]))
            return 0;
    double r = k->fn(regs, k->arrays);
    *ret = k->ret_undef ? JS_UNDEFINED : js_number(r);
    return 1;
}

static void kvik_kernel_free(JSRuntime *rt, JSFunctionBytecode *b)
{
    kkernel *k = b->kvik_kernel;
    if (!k)
        return;
    b->kvik_kernel = NULL;
    kjit_free(k->code);
    for (int i = 0; i < k->ncaps; i++)
        if (k->caps[i].kind == V_FUNC)
            JS_FreeValueRT(rt, JS_MKPTR(JS_TAG_FUNCTION_BYTECODE, k->caps[i].b));
    if (k->fills)
        JS_FreeAtomRT(rt, k->fill);
    free(k->regs);
    free(k);
}

/* The GC sees the code that a kernel holds: through its realm, that code can lead back to the function of the kernel. */
static void kvik_kernel_mark(JSRuntime *rt, JSFunctionBytecode *b, JS_MarkFunc *mark_func)
{
    kkernel *k = b->kvik_kernel;
    for (int i = 0; k && i < k->ncaps; i++)
        if (k->caps[i].kind == V_FUNC)
            mark_func(rt, &k->caps[i].b->header);
}

/* Called by JS_CallInternal for each call of a bytecode function that is not a constructor call. */
static int kvik_kernel_call(JSContext *caller, JSObject *p, JSFunctionBytecode *b, int argc, JSValueConst *argv,
                            JSValue *ret)
{
    /* The function looks up Math in its own realm. */
    JSContext *ctx = b->realm;
    (void)caller;
    if (b->kvik_kernel_state == KS_READY) {
        kkernel *k = b->kvik_kernel;
        if (kk_enter(k, p, argc, argv, ret)) {
            k->hits++;
            return 1;
        }
        /* A kernel whose guards keep failing costs each call a check: drop it. */
        if (++k->misses > 256 && k->misses > k->hits) {
            if (kk_log) {
                char where[256];
                kk_where(ctx, b, where, sizeof where);
                fprintf(stderr, "kvik kernel: dropped %s: its guards failed %u times, held %u times\n", where, k->misses,
                        k->hits);
            }
            kvik_kernel_free(ctx->rt, b);
            b->kvik_kernel_state = KS_NEVER;
        }
        return 0;
    }
    if (kk_enabled < 0) {
        const char *e = getenv("KVIK_KERNELS");
        kk_enabled = !(e && e[0] == '0');
        const char *l = getenv("KVIK_KERNEL_LOG");
        kk_log = l && l[0] && l[0] != '0';
        const char *n = getenv("KVIK_KERNEL_THRESHOLD");
        if (n && atoi(n) > 0)
            kk_threshold = atoi(n);
        const char *m = getenv("KVIK_KERNEL_MIN_OPS");
        if (m && atoi(m) >= 0)
            kk_min_ops = atoi(m);
    }
    if (!kk_enabled || b->func_kind != JS_FUNC_NORMAL) {
        b->kvik_kernel_state = KS_NEVER;
        return 0;
    }
    if (++b->kvik_kernel_calls < (uint32_t)kk_threshold)
        return 0;
    char err[200];
    kkernel *k = kk_compile(ctx, p, argc, argv, err, sizeof err);
    if (!k) {
        b->kvik_kernel_state = KS_NEVER;
        if (kk_log) {
            char where[256];
            kk_where(ctx, b, where, sizeof where);
            fprintf(stderr, "kvik kernel: not compiled %s: %s\n", where, err);
        }
        return 0;
    }
    b->kvik_kernel = k;
    b->kvik_kernel_state = KS_READY;
    return kk_enter(k, p, argc, argv, ret);
}
