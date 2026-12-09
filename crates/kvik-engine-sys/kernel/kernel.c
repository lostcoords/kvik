/* Kernels (KVIK-61): a JS function whose code fits a numeric subset runs as machine code.

   kvik.c includes this file after quickjs.c, so the internals of QuickJS are plain C structs here. JS_CallInternal
   calls kvik_kernel_call for each call of a bytecode function (patches/0001-kernel-hooks.patch). After a few calls,
   the function is translated from its bytecode into the IR of kop.h and compiled by jit.c with SLJIT. Later calls run
   the machine code when the guards hold: the argument kinds, the captured variables (read at each entry), and the
   Math functions it calls. Anything else, and every function outside the subset, runs in the interpreter as before.

   The subset: numbers and booleans, Float32Array, Int32Array, and Float64Array elements read as `a[i] ?? constant`
   and written as `a[i] = v` with `i` proven an integer, Math functions, `.fill(v)` of a typed array, loops, calls to
   other functions of the subset (inlined), and captured variables that hold numbers, typed arrays, or functions,
   read but not written. No objects, strings, closures, exceptions, or `this`.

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

typedef struct {
    vkind k;
    uint16_t r;     /* V_NUM: register; V_ARR, V_FILL: array slot */
    uint8_t isint;  /* V_NUM: an integer or +-Infinity for sure */
    uint8_t isbool;
    uint16_t ca, cb; /* V_CMP: a <cond> b */
    uint8_t cond;
    JSObject *obj;   /* V_MATHFN, V_FUNC */
    int cap;         /* V_FUNC: the capture that holds it */
} sv;

/* A captured variable that each entry reads: from the var_refs of the called function (src < 0) or of a function
   that an earlier capture holds. */
typedef struct {
    int src;
    uint16_t idx;
    uint8_t kind; /* V_NUM, V_ARR, V_FUNC */
    uint8_t isint;
    uint16_t reg;  /* V_NUM */
    uint16_t slot; /* V_ARR */
    uint16_t cls;  /* V_ARR: the class of the typed array */
    JSObject *func; /* V_FUNC: the function that was inlined */
} kcap;

/* A property that a guard reads: object, shape, and slot, re-found when the shape changes. */
typedef struct {
    JSObject *obj;
    JSAtom atom;
    JSShape *shape;
    uint32_t idx;
    JSObject *expect;
} kprop;

typedef struct {
    uint8_t nonint[KK_MAX_LOCALS];
    uint8_t ret_nonint;
    JSFunctionBytecode *b;
} locinfo;

typedef struct kkernel {
    kfn fn;
    void *code;
    double *regs;
    karr arrays[KK_MAX_ARRAYS];
    uint16_t arr_cls[KK_MAX_ARRAYS];
    int nparams;
    uint8_t param_kind[KK_MAX_PARAMS];
    uint16_t param_reg[KK_MAX_PARAMS];
    uint16_t param_cls[KK_MAX_PARAMS];
    kcap caps[KK_MAX_CAPS];
    int ncaps;
    kprop props[KK_MAX_MATH];
    int nprops;
    int ret_undef;
    JSValue held[KK_MAX_CAPS]; /* the bytecode of each inlined function, kept alive */
    int nheld;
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
    kcap caps[KK_MAX_CAPS];
    int ncaps;
    kprop props[KK_MAX_MATH];
    int nprops;
    locinfo **info; /* one allocation each: frames keep pointers to them */
    int ninfo;
    int retry;
    char err[200];
} T;

typedef struct {
    int op;
    int pos;
} patch;

typedef struct {
    JSFunctionBytecode *b;
    JSVarRef **var_refs;
    int src; /* the capture that holds this function, or -1 */
    sv args[KK_MAX_PARAMS];
    int argc;
    uint16_t loc[KK_MAX_LOCALS];
    locinfo *li;
    int *posmap;
    sv **snap;
    int *snapn;
    patch *patches;
    int npatches;
    int depth;
    int inl;
    uint16_t ret;
    int *rets;
    int nrets;
    int void_ret, value_ret; /* an inlined function: returns undefined, returns a value */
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
    uint64_t bits;
    memcpy(&bits, &v, 8);
    for (int r = 0; r < t->nregs; r++) {
        uint64_t c;
        memcpy(&c, &t->constv[r], 8);
        if (t->livein[r] == 2 && c == bits)
            return (uint16_t)r;
    }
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

static sv kk_num(uint16_t r, int isint)
{
    return (sv){.k = V_NUM, .r = r, .isint = (uint8_t)isint};
}

/* An integer: a hint for the inference only; the JIT checks each index itself. */
static int kk_integral(double v)
{
    return isfinite(v) && v == trunc(v) && fabs(v) <= 2147483648.0;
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

static int kk_slot(T *t, JSObject *p)
{
    for (int i = 0; i < t->narr; i++)
        if (t->arrobj[i] == p)
            return i;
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
    for (int i = 0; i < t->ncaps; i++) {
        kcap *c = &t->caps[i];
        if (c->src == f->src && c->idx == idx) {
            if (c->kind == V_NUM)
                *out = kk_num(c->reg, c->isint);
            else if (c->kind == V_ARR)
                *out = (sv){.k = V_ARR, .r = c->slot};
            else
                *out = (sv){.k = V_FUNC, .obj = c->func, .cap = i};
            return 0;
        }
    }
    if (t->ncaps == KK_MAX_CAPS)
        return kk_fail(t, "too many captured variables", 0);
    JSValue v = *f->var_refs[idx]->pvalue;
    int tag = JS_VALUE_GET_TAG(v);
    kcap c = {.src = f->src, .idx = (uint16_t)idx};
    if (tag == JS_TAG_INT || JS_TAG_IS_FLOAT64(tag)) {
        double d = tag == JS_TAG_INT ? JS_VALUE_GET_INT(v) : JS_VALUE_GET_FLOAT64(v);
        c.kind = V_NUM;
        c.isint = (uint8_t)kk_integral(d);
        c.reg = kk_reg(t);
        t->livein[c.reg] = 1;
        t->caps[t->ncaps++] = c;
        *out = kk_num(c.reg, c.isint);
        return 0;
    }
    if (tag == JS_TAG_OBJECT) {
        JSObject *p = JS_VALUE_GET_OBJ(v);
        if (kk_array_type(p) >= 0) {
            int s = kk_slot(t, p);
            if (s < 0)
                return kk_fail(t, "too many arrays", 0);
            c.kind = V_ARR;
            c.slot = (uint16_t)s;
            c.cls = p->class_id;
            t->caps[t->ncaps++] = c;
            *out = (sv){.k = V_ARR, .r = (uint16_t)s};
            return 0;
        }
        if (p->class_id == JS_CLASS_BYTECODE_FUNCTION) {
            c.kind = V_FUNC;
            c.func = p;
            t->caps[t->ncaps] = c;
            *out = (sv){.k = V_FUNC, .obj = p, .cap = t->ncaps};
            t->ncaps++;
            return 0;
        }
    }
    return kk_fail(t, "a captured variable outside the subset (tag %d)", tag);
}

/* A guard on obj[atom] holding the object `expect`. */
static int kk_prop(T *t, JSObject *obj, JSAtom atom, JSObject **out)
{
    JSShapeProperty *prs;
    JSProperty *pr;
    JS_FreeValue(t->ctx, JS_GetProperty(t->ctx, JS_MKPTR(JS_TAG_OBJECT, obj), atom));
    prs = find_own_property(&pr, obj, atom);
    if (!prs || (prs->flags & JS_PROP_TMASK) != JS_PROP_NORMAL)
        return kk_fail(t, "a Math binding that is not a plain property", 0);
    JSValue v = pr->u.value;
    if (JS_VALUE_GET_TAG(v) != JS_TAG_OBJECT)
        return kk_fail(t, "a Math binding that is not an object", 0);
    *out = JS_VALUE_GET_OBJ(v);
    for (int i = 0; i < t->nprops; i++)
        if (t->props[i].obj == obj && t->props[i].atom == atom)
            return 0;
    if (t->nprops == KK_MAX_MATH)
        return kk_fail(t, "too many Math functions", 0);
    t->props[t->nprops++] = (kprop){obj, atom, obj->shape, (uint32_t)(pr - obj->prop), *out};
    return 0;
}

static locinfo *kk_info(T *t, JSFunctionBytecode *b)
{
    for (int i = 0; i < t->ninfo; i++)
        if (t->info[i]->b == b)
            return t->info[i];
    t->info = realloc(t->info, (t->ninfo + 1) * sizeof(locinfo *));
    locinfo *li = calloc(1, sizeof *li);
    li->b = b;
    t->info[t->ninfo++] = li;
    return li;
}

static void kk_info_free(locinfo **info, int n)
{
    for (int i = 0; i < n; i++)
        free(info[i]);
    free(info);
}

static int kk_flow(T *t, F *f, int pos, sv *st, int n)
{
    if (!f->snap[pos]) {
        /* Fresh registers: a local's own register must not become the slot that another path writes. */
        f->snap[pos] = malloc((n ? n : 1) * sizeof(sv));
        memcpy(f->snap[pos], st, n * sizeof(sv));
        f->snapn[pos] = n;
        for (int i = 0; i < n; i++)
            if (st[i].k == V_NUM) {
                uint16_t r = kk_reg(t);
                kk_emit(t, kk_op(K_MOV, r, st[i].r, 0));
                f->snap[pos][i].r = r;
            }
        return 0;
    }
    if (f->snapn[pos] != n)
        return kk_fail(t, "stack depth differs at %d", pos);
    for (int i = 0; i < n; i++) {
        sv *want = &f->snap[pos][i];
        if (want->k != st[i].k)
            return kk_fail(t, "stack kind differs at %d", pos);
        if (want->k == V_NUM && want->r != st[i].r)
            kk_emit(t, kk_op(K_MOV, want->r, st[i].r, 0));
        if (want->k == V_NUM && !st[i].isint)
            want->isint = 0;
        if ((want->k == V_ARR || want->k == V_FILL) && want->r != st[i].r)
            return kk_fail(t, "two arrays meet at %d", pos);
    }
    return 0;
}

static void kk_jump(T *t, F *f, uint32_t kind, uint16_t a, uint16_t b, int pos)
{
    kop o = kk_op(kind, 0, a, b);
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
    if (kk_flow(t, f, pos, st, n))
        return -1;
    if (c.k == V_CMP) {
        if (when_false) {
            kop o = kk_op(K_JNOT, 0, c.ca, c.cb);
            o.c = c.cond;
            if (f->posmap[pos] >= 0) {
                o.t = (uint32_t)f->posmap[pos];
                kk_emit(t, o);
            } else {
                int at = kk_emit(t, o);
                f->patches = realloc(f->patches, (f->npatches + 1) * sizeof(patch));
                f->patches[f->npatches++] = (patch){at, pos};
            }
        } else {
            kop o = kk_op(K_JNOT, 0, c.ca, c.cb);
            o.c = c.cond;
            int skip = kk_emit(t, o);
            kk_jump(t, f, K_JMP, 0, 0, pos);
            t->ops[skip].t = (uint32_t)t->nops;
        }
        return 0;
    }
    if (c.k != V_NUM)
        return kk_fail(t, "a condition that is not a number, at %d", pos);
    if (when_false) {
        kk_jump(t, f, K_JFALSE, c.r, 0, pos);
    } else {
        int skip = kk_emit(t, kk_op(K_JFALSE, 0, c.r, 0));
        kk_jump(t, f, K_JMP, 0, 0, pos);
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
    double d = v;
    if (!isfinite(d))
        x = 0;
    else {
        double m = fmod(trunc(d), 4294967296.0);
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
    if (cf.generic_magic == js_math_min_max) {
        int is_max = fobj->u.cfunc.magic;
        if (n == 0) {
            *out = kk_num(kk_const(t, is_max ? -INFINITY : INFINITY), 0);
            return 0;
        }
        uint16_t r = a[0].r;
        int isint = a[0].isint;
        for (int i = 1; i < n; i++) {
            uint16_t d = kk_reg(t);
            kk_emit(t, kk_op(is_max ? K_MAX : K_MIN, d, r, a[i].r));
            r = d;
            isint = isint && a[i].isint;
        }
        *out = kk_num(r, isint);
        return 0;
    }
    if (cf.generic == js_math_imul && n == 2) {
        uint16_t d = kk_reg(t);
        kk_emit(t, kk_op(K_IMUL, d, a[0].r, a[1].r));
        *out = kk_num(d, 1);
        return 0;
    }
    if (cf.generic == js_math_hypot && n >= 2) {
        uint16_t r = a[0].r;
        for (int i = 1; i < n; i++) {
            uint16_t d = kk_reg(t);
            kop o = kk_op(K_CALL2, d, r, a[i].r);
            o.fn = (void *)hypot;
            kk_emit(t, o);
            r = d;
        }
        *out = kk_num(r, 0);
        return 0;
    }
    if (proto == JS_CFUNC_f_f && n == 1) {
        uint16_t d = kk_reg(t);
        if (cf.f_f == js_math_fabs) {
            kk_emit(t, kk_op(K_ABS, d, a[0].r, 0));
        } else {
            kop o = kk_op(K_CALL1, d, a[0].r, 0);
            o.fn = (void *)cf.f_f;
            kk_emit(t, o);
        }
        int isint = cf.f_f == js_math_floor || cf.f_f == js_math_round || cf.f_f == js_math_ceil ||
                    cf.f_f == js_math_trunc || (cf.f_f == js_math_fabs && a[0].isint);
        *out = kk_num(d, isint);
        return 0;
    }
    if (proto == JS_CFUNC_f_f_f && n == 2) {
        uint16_t d = kk_reg(t);
        kop o = kk_op(K_CALL2, d, a[0].r, a[1].r);
        o.fn = (void *)cf.f_f_f;
        kk_emit(t, o);
        *out = kk_num(d, 0);
        return 0;
    }
    return kk_fail(t, "a Math method with %d arguments outside the subset", n);
}

static int kk_translate(T *t, JSObject *fn, int src, sv *args, int argc, int depth, uint16_t *ret, int *ret_isint,
                        int *ret_void);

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
        if (f->snap[pos]) {
            if (!dead && kk_flow(t, f, pos, st, sp))
                return -1;
            sp = f->snapn[pos];
            memcpy(st, f->snap[pos], sp * sizeof(sv));
            dead = 0;
        }
        f->posmap[pos] = t->nops;
        int op = code[pos];
        int size = short_opcode_info(op).size;
        const uint8_t *arg = code + pos + 1;
        if (dead) {
            pos += size;
            continue;
        }
        int next = pos + size;
        switch (op) {
        case OP_push_0: case OP_push_1: case OP_push_2: case OP_push_3:
        case OP_push_4: case OP_push_5: case OP_push_6: case OP_push_7:
            PUSH(kk_num(kk_const(t, op - OP_push_0), 1));
            break;
        case OP_push_minus1: PUSH(kk_num(kk_const(t, -1), 1)); break;
        case OP_push_i8: PUSH(kk_num(kk_const(t, (int8_t)arg[0]), 1)); break;
        case OP_push_i16: PUSH(kk_num(kk_const(t, (int16_t)get_u16(arg)), 1)); break;
        case OP_push_i32: PUSH(kk_num(kk_const(t, (int32_t)get_u32(arg)), 1)); break;
        case OP_push_const8: case OP_push_const: {
            JSValue v = b->cpool[op == OP_push_const8 ? arg[0] : (int)get_u32(arg)];
            int tag = JS_VALUE_GET_TAG(v);
            if (tag == JS_TAG_INT)
                PUSH(kk_num(kk_const(t, JS_VALUE_GET_INT(v)), 1));
            else if (JS_TAG_IS_FLOAT64(tag))
                PUSH(kk_num(kk_const(t, JS_VALUE_GET_FLOAT64(v)), kk_integral(JS_VALUE_GET_FLOAT64(v))));
            else
                return kk_fail(t, "a constant that is not a number, at %d", pos);
            break;
        }
        case OP_push_true: case OP_push_false: {
            sv v = kk_num(kk_const(t, op == OP_push_true), 1);
            v.isbool = 1;
            PUSH(v);
            break;
        }
        case OP_undefined: PUSH(((sv){.k = V_UNDEF})); break;

        case OP_set_loc_uninitialized: break;
        case OP_get_loc: case OP_get_loc_check: case OP_get_loc8:
        case OP_get_loc0: case OP_get_loc1: case OP_get_loc2: case OP_get_loc3: {
            int idx = op == OP_get_loc8 ? arg[0] : (op >= OP_get_loc0 && op <= OP_get_loc3) ? op - OP_get_loc0 : get_u16(arg);
            PUSH(kk_num(f->loc[idx], !f->li->nonint[idx]));
            break;
        }
        case OP_put_loc: case OP_put_loc_check: case OP_put_loc8: case OP_set_loc: case OP_set_loc8:
        case OP_put_loc0: case OP_put_loc1: case OP_put_loc2: case OP_put_loc3:
        case OP_set_loc0: case OP_set_loc1: case OP_set_loc2: case OP_set_loc3: {
            int idx;
            if (op == OP_put_loc8 || op == OP_set_loc8)
                idx = arg[0];
            else if (op >= OP_put_loc0 && op <= OP_put_loc3)
                idx = op - OP_put_loc0;
            else if (op >= OP_set_loc0 && op <= OP_set_loc3)
                idx = op - OP_set_loc0;
            else
                idx = get_u16(arg);
            sv v = POP();
            if (v.k != V_NUM)
                return kk_fail(t, "a local that is not a number, at %d", pos);
            if (!v.isint && !f->li->nonint[idx]) {
                f->li->nonint[idx] = 1;
                t->retry = 1;
            }
            if (v.r != f->loc[idx])
                kk_emit(t, kk_op(K_MOV, f->loc[idx], v.r, 0));
            if (op == OP_set_loc || op == OP_set_loc8 || (op >= OP_set_loc0 && op <= OP_set_loc3))
                PUSH(kk_num(f->loc[idx], !f->li->nonint[idx]));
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
            if (JS_VALUE_GET_TAG(*f->var_refs[idx]->pvalue) == JS_TAG_UNINITIALIZED)
                return kk_fail(t, "a captured variable before its initialization", 0);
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
                PUSH(kk_num(kk_const(t, name[0] == 'N' ? NAN : INFINITY), 0));
            } else {
                return kk_fail(t, "a global other than Math, Infinity, and NaN, at %d", pos);
            }
            break;
        }
        case OP_get_field: case OP_get_field2: {
            JSAtom atom = get_u32(arg);
            sv o = sp > 0 ? st[sp - 1] : (sv){.k = V_UNDEF};
            if (o.k == V_MATH) {
                JSObject *global = JS_VALUE_GET_OBJ(t->ctx->global_obj);
                JSObject *math, *fobj;
                if (kk_prop(t, global, JS_ATOM_Math, &math))
                    return -1;
                JSShapeProperty *prs;
                JSProperty *pr;
                /* A read creates a lazy (autoinit) property first. */
                JS_FreeValue(t->ctx, JS_GetProperty(t->ctx, JS_MKPTR(JS_TAG_OBJECT, math), atom));
                prs = find_own_property(&pr, math, atom);
                if (!prs || (prs->flags & JS_PROP_TMASK) != JS_PROP_NORMAL) {
                    char name[64];
                    JS_AtomGetStr(t->ctx, name, sizeof name, atom);
                    snprintf(t->err, sizeof t->err, "Math.%s is outside the subset (flags %d)", name, prs ? prs->flags : -1);
                    return -1;
                }
                JSValue v = pr->u.value;
                sv s;
                if (JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT) {
                    if (kk_prop(t, math, atom, &fobj))
                        return -1;
                    s = (sv){.k = V_MATHFN, .obj = fobj};
                } else if (JS_TAG_IS_FLOAT64(JS_VALUE_GET_TAG(v)) && !(prs->flags & (JS_PROP_WRITABLE | JS_PROP_CONFIGURABLE))) {
                    /* Math.PI and the other constants cannot change */
                    double d = JS_VALUE_GET_FLOAT64(v);
                    s = kk_num(kk_const(t, d), kk_integral(d));
                } else {
                    return kk_fail(t, "a Math property outside the subset", 0);
                }
                if (op == OP_get_field)
                    sp--;
                PUSH(s);
            } else if (o.k == V_ARR && op == OP_get_field2) {
                JSValue arr = JS_MKPTR(JS_TAG_OBJECT, t->arrobj[o.r]);
                JSValue v = JS_GetProperty(t->ctx, arr, atom);
                int ok = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT && JS_VALUE_GET_OBJ(v)->class_id == JS_CLASS_C_FUNCTION &&
                         JS_VALUE_GET_OBJ(v)->u.cfunc.c_function.generic == js_typed_array_fill;
                JS_FreeValue(t->ctx, v);
                if (!ok)
                    return kk_fail(t, "an array method other than fill, at %d", pos);
                PUSH(((sv){.k = V_FILL, .r = o.r}));
            } else {
                return kk_fail(t, "a property read outside the subset, at %d", pos);
            }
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
            int isint = 0;
            kop o;
            switch (op) {
            case OP_add: o = kk_op(K_ADD, d, x.r, y.r); isint = x.isint && y.isint; break;
            case OP_sub: o = kk_op(K_SUB, d, x.r, y.r); isint = x.isint && y.isint; break;
            case OP_mul: o = kk_op(K_MUL, d, x.r, y.r); isint = x.isint && y.isint; break;
            case OP_div: o = kk_op(K_DIV, d, x.r, y.r); break;
            case OP_pow: o = kk_op(K_CALL2, d, x.r, y.r); o.fn = (void *)js_math_pow; break;
            case OP_mod: o = kk_op(K_CALL2, d, x.r, y.r); o.fn = (void *)fmod; break;
            case OP_xor: o = kk_op(K_XOR, d, x.r, y.r); isint = 1; break;
            case OP_sar: o = kk_op(K_SAR, d, x.r, y.r); isint = 1; break;
            case OP_shr: o = kk_op(K_SHR, d, x.r, y.r); break;
            case OP_and: o = kk_op(K_AND, d, x.r, y.r); isint = 1; break;
            case OP_or: o = kk_op(K_OR, d, x.r, y.r); isint = 1; break;
            default: o = kk_op(K_SHL, d, x.r, y.r); isint = 1; break;
            }
            kk_emit(t, o);
            PUSH(kk_num(d, isint));
            break;
        }
        case OP_neg: {
            sv x = POP();
            if (x.k != V_NUM)
                return kk_fail(t, "neg of a value that is not a number", 0);
            uint16_t d = kk_reg(t);
            kk_emit(t, kk_op(K_NEG, d, x.r, 0));
            PUSH(kk_num(d, x.isint));
            break;
        }
        case OP_post_inc: case OP_inc: {
            sv x = POP();
            if (x.k != V_NUM || x.isbool)
                return kk_fail(t, "++ of a value that is not a number", 0);
            uint16_t d = kk_reg(t);
            kk_emit(t, kk_op(K_ADD, d, x.r, kk_const(t, 1)));
            if (op == OP_post_inc)
                PUSH(x);
            PUSH(kk_num(d, x.isint));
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
            int target = (op == OP_if_false || op == OP_if_true) ? pos + 1 + (int32_t)get_u32(arg) : pos + 1 + (int8_t)arg[0];
            sv c = POP();
            if (kk_cond(t, f, op == OP_if_false || op == OP_if_false8, c, target, st, sp))
                return -1;
            break;
        }
        case OP_goto: case OP_goto8: case OP_goto16: {
            int target = op == OP_goto ? pos + 1 + (int32_t)get_u32(arg)
                       : op == OP_goto16 ? pos + 1 + (int16_t)get_u16(arg) : pos + 1 + (int8_t)arg[0];
            if (target <= pos) {
                if (sp != 0 || f->posmap[target] < 0)
                    return kk_fail(t, "a backward jump with a stack, at %d", pos);
            } else if (kk_flow(t, f, target, st, sp)) {
                return -1;
            }
            kk_jump(t, f, K_JMP, 0, 0, target);
            dead = 1;
            break;
        }

        case OP_get_array_el: {
            sv i = POP(), a = POP();
            if (a.k != V_ARR || i.k != V_NUM)
                return kk_fail(t, "an element read outside the subset, at %d", pos);
            /* Only `a[i] ?? <constant>`: dup, is_undefined_or_null, if_false L, drop, push, L: */
            int p = next;
            if (code[p] != OP_dup || code[p + 1] != OP_is_undefined_or_null)
                return kk_fail(t, "an element read without ??, at %d", pos);
            p += 2;
            int l;
            if (code[p] == OP_if_false8) {
                l = p + 1 + (int8_t)code[p + 1];
                p += 2;
            } else if (code[p] == OP_if_false) {
                l = p + 1 + (int32_t)get_u32(code + p + 1);
                p += 5;
            } else {
                return kk_fail(t, "an element read without ??, at %d", pos);
            }
            if (code[p] != OP_drop)
                return kk_fail(t, "an element read without ??, at %d", pos);
            p += 1;
            sv dflt;
            int pop = code[p];
            if (pop >= OP_push_0 && pop <= OP_push_7) {
                dflt = kk_num(kk_const(t, pop - OP_push_0), 1);
            } else if (pop == OP_push_minus1) {
                dflt = kk_num(kk_const(t, -1), 1);
            } else if (pop == OP_push_i8) {
                dflt = kk_num(kk_const(t, (int8_t)code[p + 1]), 1);
            } else if (pop == OP_push_const8) {
                JSValue v = b->cpool[code[p + 1]];
                if (JS_VALUE_GET_TAG(v) == JS_TAG_INT)
                    dflt = kk_num(kk_const(t, JS_VALUE_GET_INT(v)), 1);
                else if (JS_TAG_IS_FLOAT64(JS_VALUE_GET_TAG(v)))
                    dflt = kk_num(kk_const(t, JS_VALUE_GET_FLOAT64(v)), kk_integral(JS_VALUE_GET_FLOAT64(v)));
                else
                    return kk_fail(t, "a ?? default outside the subset, at %d", pos);
            } else {
                return kk_fail(t, "a ?? default outside the subset, at %d", pos);
            }
            p += short_opcode_info(pop).size;
            if (p != l)
                return kk_fail(t, "a ?? default outside the subset, at %d", pos);
            uint16_t d = kk_reg(t);
            kop o = kk_op(K_LOADI, d, i.r, dflt.r);
            o.c = a.r;
            kk_emit(t, o);
            PUSH(kk_num(d, t->arr_type[a.r] == KA_I32 && dflt.isint));
            for (int q = next; q < l; q++)
                f->posmap[q] = t->nops;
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
            int risint, rvoid;
            if (kk_translate(t, fnv.obj, fnv.cap, &st[sp - n], n, f->depth + 1, &r, &risint, &rvoid))
                return -1;
            sp -= n + 1;
            /* a call that returns undefined: only a statement may use it */
            if (rvoid)
                PUSH(((sv){.k = V_UNDEF}));
            else
                PUSH(kk_num(r, risint));
            if (op == OP_tail_call)
                goto do_return;
            break;
        }
        case OP_return:
        do_return: {
            sv v = POP();
            if (v.k != V_NUM || v.isbool)
                return kk_fail(t, "a return of a value that is not a number", 0);
            if (f->inl) {
                f->value_ret = 1;
                if (!v.isint && !f->li->ret_nonint) {
                    f->li->ret_nonint = 1;
                    t->retry = 1;
                }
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
            if (f->inl) {
                f->void_ret = 1;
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

static int kk_translate(T *t, JSObject *fn, int src, sv *args, int argc, int depth, uint16_t *ret, int *ret_isint,
                        int *ret_void)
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
    F f;
    memset(&f, 0, sizeof f);
    f.b = b;
    f.var_refs = fn->u.func.var_refs;
    f.src = src;
    f.argc = argc;
    f.depth = depth;
    f.li = kk_info(t, b);
    for (int i = 0; i < argc; i++)
        f.args[i] = args[i];
    for (int i = 0; i < b->var_count; i++)
        f.loc[i] = kk_reg(t);
    f.posmap = malloc((b->byte_code_len + 1) * sizeof(int));
    for (int i = 0; i <= b->byte_code_len; i++)
        f.posmap[i] = -1;
    f.snap = calloc(b->byte_code_len + 1, sizeof(sv *));
    f.snapn = calloc(b->byte_code_len + 1, sizeof(int));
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
        if (ret) {
            if (f.void_ret && f.value_ret)
                r = kk_fail(t, "an inlined function that returns both undefined and a value", 0);
            *ret = f.ret;
            *ret_isint = !f.li->ret_nonint;
            *ret_void = f.void_ret;
        }
    }
    for (int i = 0; i <= b->byte_code_len; i++)
        free(f.snap[i]);
    free(f.snap);
    free(f.snapn);
    free(f.posmap);
    free(f.patches);
    free(f.rets);
    return r;
}

static void kk_t_free(T *t)
{
    free(t->ops);
    free(t->livein);
    free(t->constv);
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

/* Compile `p` for the arguments of this call. */
static kkernel *kk_compile(JSContext *ctx, JSObject *p, int argc, JSValueConst *argv, char *err, size_t errn)
{
    JSFunctionBytecode *b = p->u.func.function_bytecode;
    T t;
    memset(&t, 0, sizeof t);
    locinfo **info = NULL;
    int ninfo = 0;
    int nparams = b->arg_count;
    if (nparams > KK_MAX_PARAMS || argc < nparams) {
        snprintf(err, errn, "%s", argc < nparams ? "a call with fewer arguments than parameters" : "too many parameters");
        return NULL;
    }
    for (int attempt = 1; attempt <= 8; attempt++) {
        kk_t_free(&t);
        memset(&t, 0, sizeof t);
        t.ctx = ctx;
        t.info = info;
        t.ninfo = ninfo;
        sv args[KK_MAX_PARAMS];
        uint8_t kind[KK_MAX_PARAMS];
        uint16_t cls[KK_MAX_PARAMS];
        for (int i = 0; i < nparams; i++) {
            int tag = JS_VALUE_GET_TAG(argv[i]);
            if (tag == JS_TAG_INT || JS_TAG_IS_FLOAT64(tag)) {
                uint16_t r = kk_reg(&t);
                t.livein[r] = 1;
                args[i] = kk_num(r, 0);
                kind[i] = V_NUM;
            } else if (tag == JS_TAG_OBJECT && kk_array_type(JS_VALUE_GET_OBJ(argv[i])) >= 0) {
                int s = kk_slot(&t, JS_VALUE_GET_OBJ(argv[i]));
                args[i] = (sv){.k = V_ARR, .r = (uint16_t)s};
                kind[i] = V_ARR;
                cls[i] = JS_VALUE_GET_OBJ(argv[i])->class_id;
            } else {
                snprintf(err, errn, "argument %d is not a number or a typed array", i);
                kk_t_free(&t);
                kk_info_free(t.info, t.ninfo);
                return NULL;
            }
        }
        int r = kk_translate(&t, p, -1, args, nparams, 0, NULL, NULL, NULL);
        info = t.info;
        ninfo = t.ninfo;
        if (r) {
            snprintf(err, errn, "%s", t.err);
            kk_t_free(&t);
            kk_info_free(info, ninfo);
            return NULL;
        }
        if (t.retry && attempt < 8)
            continue;
        int loop = 0;
        for (int i = 0; i < t.nops; i++) {
            uint32_t kd = t.ops[i].kind;
            if ((kd == K_JMP || kd == K_JNOT || kd == K_JNOTLT || kd == K_JFALSE || kd == K_INCLT) && t.ops[i].t <= (uint32_t)i)
                loop = 1;
        }
        if (!loop && t.nops < kk_min_ops) {
            snprintf(err, errn, "%d ops and no loop: too small to pay for the entry of a kernel", t.nops);
            kk_t_free(&t);
            kk_info_free(info, ninfo);
            return NULL;
        }
        /* Number parameters are registers 0.. in order: kk_reg gave them first. */
        uint8_t *livein = calloc(t.nregs ? t.nregs : 1, 1);
        for (int i = 0; i < t.nregs; i++)
            livein[i] = t.livein[i] != 0;
        void *code = NULL;
        kfn fn = kjit_compile(t.ops, t.nops, t.nregs, livein, t.arr_type, &code);
        free(livein);
        if (!fn) {
            snprintf(err, errn, "%s", "the JIT could not allocate executable memory");
            kk_t_free(&t);
            kk_info_free(info, ninfo);
            return NULL;
        }
        kkernel *k = calloc(1, sizeof *k);
        k->fn = fn;
        k->code = code;
        k->regs = calloc(t.nregs + 1, sizeof(double));
        for (int i = 0; i < t.nregs; i++)
            if (t.livein[i] == 2)
                k->regs[i] = t.constv[i];
        memcpy(k->arrays, t.arrs, sizeof t.arrs);
        memcpy(k->arr_cls, t.arr_cls, sizeof t.arr_cls);
        k->nparams = nparams;
        for (int i = 0, nr = 0; i < nparams; i++) {
            k->param_kind[i] = kind[i];
            if (kind[i] == V_NUM)
                k->param_reg[i] = (uint16_t)nr++;
            else {
                k->param_reg[i] = args[i].r; /* the slot */
                k->param_cls[i] = cls[i];
            }
        }
        memcpy(k->caps, t.caps, t.ncaps * sizeof(kcap));
        k->ncaps = t.ncaps;
        memcpy(k->props, t.props, t.nprops * sizeof(kprop));
        k->nprops = t.nprops;
        for (int i = 0; i < t.ncaps; i++)
            if (t.caps[i].kind == V_FUNC)
                k->held[k->nheld++] = JS_DupValue(ctx, JS_MKPTR(JS_TAG_FUNCTION_BYTECODE, t.caps[i].func->u.func.function_bytecode));
        if (kk_log) {
            char where[256];
            kk_where(ctx, b, where, sizeof where);
            fprintf(stderr, "kvik kernel: compiled %s: %d ops, %d registers, %d captures, %d attempts\n", where, t.nops,
                    t.nregs, t.ncaps, attempt);
        }
        kk_t_free(&t);
        kk_info_free(info, ninfo);
        return k;
    }
    snprintf(err, errn, "%s", "the integer inference did not settle");
    kk_t_free(&t);
    kk_info_free(info, ninfo);
    return NULL;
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

/* Run the kernel of `b` when the guards hold. Returns 1 with `*ret` set when it ran. */
static int kk_enter(JSContext *ctx, kkernel *k, JSObject *p, int argc, JSValueConst *argv, JSValue *ret)
{
    if (argc < k->nparams)
        return 0;
    double *regs = k->regs;
    for (int i = 0; i < k->nparams; i++) {
        JSValueConst v = argv[i];
        int tag = JS_VALUE_GET_TAG(v);
        if (k->param_kind[i] == V_NUM) {
            if (tag == JS_TAG_INT)
                regs[k->param_reg[i]] = JS_VALUE_GET_INT(v);
            else if (JS_TAG_IS_FLOAT64(tag))
                regs[k->param_reg[i]] = JS_VALUE_GET_FLOAT64(v);
            else
                return 0;
        } else {
            if (tag != JS_TAG_OBJECT || JS_VALUE_GET_OBJ(v)->class_id != k->param_cls[i])
                return 0;
            JSObject *a = JS_VALUE_GET_OBJ(v);
            k->arrays[k->param_reg[i]] = (karr){a->u.array.u.float_ptr, a->u.array.count};
        }
    }
    /* The captures, in order: a function capture comes before the captures of its body. */
    JSVarRef **srcs[KK_MAX_CAPS];
    for (int i = 0; i < k->ncaps; i++) {
        kcap *c = &k->caps[i];
        JSVarRef **vr = c->src < 0 ? p->u.func.var_refs : srcs[c->src];
        JSValue v = *vr[c->idx]->pvalue;
        int tag = JS_VALUE_GET_TAG(v);
        switch (c->kind) {
        case V_NUM: {
            double d;
            if (tag == JS_TAG_INT)
                d = JS_VALUE_GET_INT(v);
            else if (JS_TAG_IS_FLOAT64(tag))
                d = JS_VALUE_GET_FLOAT64(v);
            else
                return 0;
            if (c->isint && !kk_integral(d))
                return 0;
            regs[c->reg] = d;
            break;
        }
        case V_ARR: {
            if (tag != JS_TAG_OBJECT || JS_VALUE_GET_OBJ(v)->class_id != c->cls)
                return 0;
            JSObject *a = JS_VALUE_GET_OBJ(v);
            k->arrays[c->slot] = (karr){a->u.array.u.float_ptr, a->u.array.count};
            break;
        }
        default:
            if (tag != JS_TAG_OBJECT || JS_VALUE_GET_OBJ(v) != c->func)
                return 0;
            srcs[i] = c->func->u.func.var_refs;
            break;
        }
    }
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
    for (int i = 0; i < k->nheld; i++)
        JS_FreeValueRT(rt, k->held[i]);
    free(k->regs);
    free(k);
}

/* Called by JS_CallInternal for each call of a bytecode function that is not a constructor call. */
static int kvik_kernel_call(JSContext *ctx, JSObject *p, JSFunctionBytecode *b, int argc, JSValueConst *argv,
                            JSValue *ret)
{
    if (b->kvik_kernel_state == KS_READY) {
        kkernel *k = b->kvik_kernel;
        if (kk_enter(ctx, k, p, argc, argv, ret)) {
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
    /* A function that returns undefined: every return of its body is return_undef. A function with both kinds of
       return stays in the interpreter. */
    int undef = 0, value = 0;
    for (int pos = 0; pos < b->byte_code_len; pos += short_opcode_info(b->byte_code_buf[pos]).size) {
        int op = b->byte_code_buf[pos];
        undef |= op == OP_return_undef;
        value |= op == OP_return || op == OP_tail_call || op == OP_tail_call_method;
    }
    if (undef && value) {
        b->kvik_kernel = k;
        kvik_kernel_free(ctx->rt, b);
        b->kvik_kernel_state = KS_NEVER;
        if (kk_log) {
            char where[256];
            kk_where(ctx, b, where, sizeof where);
            fprintf(stderr, "kvik kernel: not compiled %s: it returns both undefined and a value\n", where);
        }
        return 0;
    }
    k->ret_undef = undef;
    b->kvik_kernel = k;
    b->kvik_kernel_state = KS_READY;
    return kk_enter(ctx, k, p, argc, argv, ret);
}
