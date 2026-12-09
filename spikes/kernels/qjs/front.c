/* KVIK-61 step 2: the kernel front end on QuickJS bytecode.

   It reads the bytecode of a JS function that QuickJS already compiled, runs its stack abstractly, and writes the
   kernel IR of csrc/kop.h, which csrc/jit2.c compiles with SLJIT. Calls to other JS functions are inlined; Math.*
   calls go to the very C functions that the Math object holds; captured module variables are read once at compile
   time (a number becomes a constant register, a Float32Array an array slot). Anything outside the subset makes the
   translation fail with a reason, and the function stays in QuickJS.

   It is a unity build with quickjs.c, as kvik.c is, so the internals are plain C structs. The harness at the end runs
   each kernel of js/kernels.mjs on QuickJS and on the JIT and compares the checksums. */

#include "quickjs.c"

#include <time.h>

#include "../csrc/kop.h"

#define MAX_STACK 64
#define MAX_ARRAYS 64
#define MAX_DEPTH 4

typedef enum { V_NUM, V_ARR, V_MATH, V_MATHFN, V_FILL, V_FUNC, V_CMP, V_UNDEF } vkind;

typedef struct {
    vkind k;
    uint16_t r;    /* V_NUM: register; V_ARR, V_FILL: array slot */
    uint8_t isint; /* V_NUM: an integer, or +-Infinity, for sure */
    uint8_t isbool;
    uint16_t ca, cb; /* V_CMP: a < b */
    JSObject *obj;   /* V_MATHFN, V_FUNC */
} sv;

/* Per function, per local: may it hold a non-integer? Persists across the attempts of one translation. */
typedef struct {
    JSFunctionBytecode *b;
    uint8_t nonint[256];
    uint8_t ret_nonint;
} locinfo;

typedef struct {
    JSContext *ctx;
    kop *ops;
    int nops, capops;
    int nregs;
    uint8_t *livein;
    double *constv;
    int capregs;
    JSObject *arrobj[MAX_ARRAYS];
    karr arrs[MAX_ARRAYS];
    int narr;
    locinfo info[16];
    int ninfo;
    int retry;
    char err[256];
} T;

typedef struct {
    int op;  /* IR op to patch */
    int pos; /* bytecode position of the target */
} patch;

typedef struct {
    JSFunctionBytecode *b;
    JSVarRef **var_refs;
    sv args[16];
    int argc;
    uint16_t loc[256];
    locinfo *li;
    int *posmap;   /* bytecode position -> IR op index */
    sv **snap;     /* bytecode position -> the stack expected there */
    int *snapn;
    patch *patches;
    int npatches;
    int depth;
    /* An inlined call: its result register and the jumps to its continuation. */
    int inl;
    uint16_t ret;
    int *rets;
    int nrets;
    uint8_t ret_isint;
} F;

static int fail(T *t, const char *msg, int arg)
{
    if (!t->err[0])
        snprintf(t->err, sizeof t->err, msg, arg);
    return -1;
}

static uint16_t reg(T *t)
{
    if (t->nregs == t->capregs) {
        t->capregs = t->capregs ? t->capregs * 2 : 256;
        t->livein = realloc(t->livein, t->capregs);
        t->constv = realloc(t->constv, t->capregs * sizeof(double));
    }
    t->livein[t->nregs] = 0;
    return (uint16_t)t->nregs++;
}

static uint16_t konst(T *t, double v)
{
    uint64_t bits;
    memcpy(&bits, &v, 8);
    for (int r = 0; r < t->nregs; r++) {
        uint64_t c;
        memcpy(&c, &t->constv[r], 8);
        if (t->livein[r] == 2 && c == bits)
            return (uint16_t)r;
    }
    uint16_t r = reg(t);
    t->livein[r] = 2; /* 2: a constant; 1: a parameter */
    t->constv[r] = v;
    return r;
}

static int emit(T *t, kop o)
{
    if (t->nops == t->capops) {
        t->capops = t->capops ? t->capops * 2 : 256;
        t->ops = realloc(t->ops, t->capops * sizeof(kop));
    }
    t->ops[t->nops] = o;
    return t->nops++;
}

static kop K(uint32_t kind, uint16_t d, uint16_t a, uint16_t b)
{
    return (kop){.kind = kind, .d = d, .a = a, .b = b};
}

static int is_integral_const(double v)
{
    return isfinite(v) && v == trunc(v);
}

static sv num(uint16_t r, int isint)
{
    return (sv){.k = V_NUM, .r = r, .isint = (uint8_t)isint};
}

static int array_slot(T *t, JSObject *p)
{
    for (int i = 0; i < t->narr; i++)
        if (t->arrobj[i] == p)
            return i;
    if (t->narr == MAX_ARRAYS)
        return -1;
    t->arrobj[t->narr] = p;
    t->arrs[t->narr] = (karr){p->u.array.u.float_ptr, p->u.array.count};
    return t->narr++;
}

/* The kernel value of a JS value read at compile time. */
static int value(T *t, JSValueConst v, sv *out)
{
    if (JS_VALUE_GET_TAG(v) == JS_TAG_INT) {
        *out = num(konst(t, JS_VALUE_GET_INT(v)), 1);
        return 0;
    }
    if (JS_TAG_IS_FLOAT64(JS_VALUE_GET_TAG(v))) {
        double d = JS_VALUE_GET_FLOAT64(v);
        *out = num(konst(t, d), is_integral_const(d) || isinf(d));
        return 0;
    }
    if (JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT) {
        JSObject *p = JS_VALUE_GET_OBJ(v);
        if (p->class_id == JS_CLASS_FLOAT32_ARRAY) {
            int s = array_slot(t, p);
            if (s < 0)
                return fail(t, "too many arrays", 0);
            *out = (sv){.k = V_ARR, .r = (uint16_t)s};
            return 0;
        }
        if (p->class_id == JS_CLASS_BYTECODE_FUNCTION) {
            *out = (sv){.k = V_FUNC, .obj = p};
            return 0;
        }
    }
    return fail(t, "a captured value of tag %d", JS_VALUE_GET_TAG(v));
}

static void numeric(T *t, sv *v)
{
    (void)t;
    if (v->k != V_NUM)
        v->k = V_UNDEF; /* makes the caller fail */
}

static locinfo *info_of(T *t, JSFunctionBytecode *b)
{
    for (int i = 0; i < t->ninfo; i++)
        if (t->info[i].b == b)
            return &t->info[i];
    locinfo *li = &t->info[t->ninfo++];
    memset(li, 0, sizeof *li);
    li->b = b;
    return li;
}

/* Record that the stack `st` (n values) flows to bytecode position `pos`, emitting moves when a stack is already
   expected there. */
static int flow(T *t, F *f, int pos, sv *st, int n)
{
    if (!f->snap[pos]) {
        /* Fresh registers: a local's own register must not become the slot that another path writes. */
        f->snap[pos] = malloc((n ? n : 1) * sizeof(sv));
        memcpy(f->snap[pos], st, n * sizeof(sv));
        f->snapn[pos] = n;
        for (int i = 0; i < n; i++)
            if (st[i].k == V_NUM) {
                uint16_t r = reg(t);
                emit(t, K(K_MOV, r, st[i].r, 0));
                f->snap[pos][i].r = r;
            }
        return 0;
    }
    if (f->snapn[pos] != n)
        return fail(t, "stack depth differs at %d", pos);
    for (int i = 0; i < n; i++) {
        sv *want = &f->snap[pos][i];
        if (want->k != st[i].k)
            return fail(t, "stack kind differs at %d", pos);
        if (want->k == V_NUM && want->r != st[i].r)
            emit(t, K(K_MOV, want->r, st[i].r, 0));
        if (want->k == V_NUM && !st[i].isint)
            want->isint = 0;
    }
    return 0;
}

static int jump_to(T *t, F *f, uint32_t kind, uint16_t a, uint16_t b, int pos)
{
    kop o = K(kind, 0, a, b);
    if (pos < (int)f->b->byte_code_len && f->posmap[pos] >= 0) {
        o.t = (uint32_t)f->posmap[pos];
        return emit(t, o);
    }
    int at = emit(t, o);
    f->patches = realloc(f->patches, (f->npatches + 1) * sizeof(patch));
    f->patches[f->npatches++] = (patch){at, pos};
    return at;
}

/* A conditional jump. The moves into the registers of the target run on both branches, which is harmless: every
   path into the target writes them again. */
static int cond_jump(T *t, F *f, int when_false, sv c, int pos, sv *st, int n)
{
    if (flow(t, f, pos, st, n))
        return -1;
    if (c.k == V_CMP) {
        if (when_false) {
            jump_to(t, f, K_JNOTLT, c.ca, c.cb, pos);
        } else {
            int skip = emit(t, K(K_JNOTLT, 0, c.ca, c.cb));
            jump_to(t, f, K_JMP, 0, 0, pos);
            t->ops[skip].t = (uint32_t)t->nops;
        }
        return 0;
    }
    if (c.k != V_NUM)
        return fail(t, "a condition that is not a number, at %d", pos);
    if (when_false) {
        jump_to(t, f, K_JFALSE, c.r, 0, pos);
    } else {
        int skip = emit(t, K(K_JFALSE, 0, c.r, 0));
        jump_to(t, f, K_JMP, 0, 0, pos);
        t->ops[skip].t = (uint32_t)t->nops;
    }
    return 0;
}

static int translate(T *t, JSObject *fn, sv *args, int argc, int depth, F *caller_inline, uint16_t *ret, int *ret_isint);

/* The function at `p` of a Math method call, by what it is, not by its name. */
static int math_call(T *t, JSObject *fobj, sv *a, int n, sv *out)
{
    if (fobj->class_id != JS_CLASS_C_FUNCTION)
        return fail(t, "a Math method that is not a C function", 0);
    for (int i = 0; i < n; i++)
        if (a[i].k != V_NUM)
            return fail(t, "a Math argument that is not a number", 0);
    JSCFunctionType cf = fobj->u.cfunc.c_function;
    int proto = fobj->u.cfunc.cproto;
    if (cf.generic_magic == js_math_min_max && n == 2) {
        uint16_t d = reg(t);
        emit(t, K(fobj->u.cfunc.magic ? K_MAX : K_MIN, d, a[0].r, a[1].r));
        *out = num(d, a[0].isint && a[1].isint);
        return 0;
    }
    if (cf.generic == js_math_hypot && n >= 2) {
        uint16_t r = a[0].r;
        for (int i = 1; i < n; i++) {
            uint16_t d = reg(t);
            kop o = K(K_CALL2, d, r, a[i].r);
            o.fn = (void *)hypot;
            emit(t, o);
            r = d;
        }
        *out = num(r, 0);
        return 0;
    }
    if (proto == JS_CFUNC_f_f && n == 1) {
        uint16_t d = reg(t);
        kop o = K(K_CALL1, d, a[0].r, 0);
        o.fn = (void *)cf.f_f;
        emit(t, o);
        *out = num(d, cf.f_f == js_math_floor || cf.f_f == js_math_round);
        return 0;
    }
    if (proto == JS_CFUNC_f_f_f && n == 2) {
        uint16_t d = reg(t);
        kop o = K(K_CALL2, d, a[0].r, a[1].r);
        o.fn = (void *)cf.f_f_f;
        emit(t, o);
        *out = num(d, 0);
        return 0;
    }
    return fail(t, "a Math method with %d arguments that the subset lacks", n);
}

static void kfill(const karr *a, double v)
{
    for (size_t i = 0; i < a->len; i++)
        a->ptr[i] = (float)v;
}

/* Translate the body of `f`. */
static int body(T *t, F *f)
{
    JSFunctionBytecode *b = f->b;
    const uint8_t *code = b->byte_code_buf;
    int len = b->byte_code_len;
    sv st[MAX_STACK];
    int sp = 0;
    int dead = 0; /* after an unconditional jump, until a position that something jumps to */
#define PUSH(v) do { if (sp == MAX_STACK) return fail(t, "stack overflow", 0); st[sp++] = (v); } while (0)
#define POP() (sp > 0 ? st[--sp] : (sv){.k = V_UNDEF})

    for (int pos = 0; pos < len;) {
        if (f->snap[pos]) {
            if (!dead && flow(t, f, pos, st, sp))
                return -1;
            sp = f->snapn[pos];
            memcpy(st, f->snap[pos], sp * sizeof(sv));
            dead = 0;
        }
        f->posmap[pos] = t->nops;
        int op = code[pos];
        const JSOpCode *oi = &short_opcode_info(op);
        int size = oi->size;
        const uint8_t *arg = code + pos + 1;
        if (dead) {
            pos += size;
            continue;
        }
        int next = pos + size;
        switch (op) {
        /* constants */
        case OP_push_0: case OP_push_1: case OP_push_2: case OP_push_3:
        case OP_push_4: case OP_push_5: case OP_push_6: case OP_push_7:
            PUSH(num(konst(t, op - OP_push_0), 1));
            break;
        case OP_push_minus1: PUSH(num(konst(t, -1), 1)); break;
        case OP_push_i8: PUSH(num(konst(t, (int8_t)arg[0]), 1)); break;
        case OP_push_i16: PUSH(num(konst(t, (int16_t)get_u16(arg)), 1)); break;
        case OP_push_i32: PUSH(num(konst(t, (int32_t)get_u32(arg)), 1)); break;
        case OP_push_const8: case OP_push_const: {
            int idx = op == OP_push_const8 ? arg[0] : (int)get_u32(arg);
            sv v;
            if (value(t, b->cpool[idx], &v) || v.k != V_NUM)
                return fail(t, "a constant that is not a number", 0);
            PUSH(v);
            break;
        }
        case OP_push_true: case OP_push_false: {
            sv v = num(konst(t, op == OP_push_true), 1);
            v.isbool = 1;
            PUSH(v);
            break;
        }
        case OP_undefined: PUSH(((sv){.k = V_UNDEF})); break;

        /* locals and arguments */
        case OP_set_loc_uninitialized: break;
        case OP_get_loc: case OP_get_loc_check: case OP_get_loc8:
        case OP_get_loc0: case OP_get_loc1: case OP_get_loc2: case OP_get_loc3: {
            int idx = op == OP_get_loc8 ? arg[0] : (op >= OP_get_loc0 && op <= OP_get_loc3) ? op - OP_get_loc0 : get_u16(arg);
            PUSH(num(f->loc[idx], !f->li->nonint[idx]));
            break;
        }
        case OP_put_loc: case OP_put_loc_check: case OP_put_loc8: case OP_set_loc: case OP_set_loc8:
        case OP_put_loc0: case OP_put_loc1: case OP_put_loc2: case OP_put_loc3: {
            int idx = op == OP_put_loc8 || op == OP_set_loc8 ? arg[0]
                    : (op >= OP_put_loc0 && op <= OP_put_loc3) ? op - OP_put_loc0 : get_u16(arg);
            sv v = POP();
            numeric(t, &v);
            if (v.k != V_NUM)
                return fail(t, "a local that is not a number, at %d", pos);
            if (!v.isint && !f->li->nonint[idx]) {
                f->li->nonint[idx] = 1;
                t->retry = 1;
            }
            if (v.r != f->loc[idx])
                emit(t, K(K_MOV, f->loc[idx], v.r, 0));
            if (op == OP_set_loc || op == OP_set_loc8)
                PUSH(num(f->loc[idx], !f->li->nonint[idx]));
            break;
        }
        case OP_get_arg: case OP_get_arg0: case OP_get_arg1: case OP_get_arg2: case OP_get_arg3: {
            int idx = op == OP_get_arg ? get_u16(arg) : op - OP_get_arg0;
            if (idx >= f->argc)
                return fail(t, "a missing argument %d", idx);
            PUSH(f->args[idx]);
            break;
        }

        /* captured variables */
        case OP_get_var_ref: case OP_get_var_ref_check:
        case OP_get_var_ref0: case OP_get_var_ref1: case OP_get_var_ref2: case OP_get_var_ref3: {
            int idx = (op >= OP_get_var_ref0 && op <= OP_get_var_ref3) ? op - OP_get_var_ref0 : get_u16(arg);
            JSValue v = *f->var_refs[idx]->pvalue;
            if (JS_VALUE_GET_TAG(v) == JS_TAG_UNINITIALIZED)
                return fail(t, "a captured variable before its initialization", 0);
            sv s;
            if (value(t, v, &s))
                return -1;
            PUSH(s);
            break;
        }
        case OP_get_var: {
            JSAtom atom = get_u32(arg);
            if (atom != JS_ATOM_Math)
                return fail(t, "a global other than Math", 0);
            PUSH(((sv){.k = V_MATH}));
            break;
        }
        case OP_get_field: case OP_get_field2: {
            JSAtom atom = get_u32(arg);
            sv o = st[sp - 1];
            if (o.k == V_MATH) {
                JSValue global = JS_GetGlobalObject(t->ctx);
                JSValue math = JS_GetProperty(t->ctx, global, JS_ATOM_Math);
                JS_FreeValue(t->ctx, global);
                JSValue v = JS_GetProperty(t->ctx, math, atom);
                JS_FreeValue(t->ctx, math);
                sv s;
                if (JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT)
                    s = (sv){.k = V_MATHFN, .obj = JS_VALUE_GET_OBJ(v)};
                else if (value(t, v, &s))
                    return -1;
                JS_FreeValue(t->ctx, v); /* Math keeps it alive */
                if (op == OP_get_field)
                    sp--;
                PUSH(s);
            } else if (o.k == V_ARR && op == OP_get_field2) {
                /* Only the fill of the typed array prototype, by identity. */
                JSValue arr = JS_MKPTR(JS_TAG_OBJECT, t->arrobj[o.r]);
                JSValue v = JS_GetProperty(t->ctx, arr, atom);
                int ok = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT && JS_VALUE_GET_OBJ(v)->class_id == JS_CLASS_C_FUNCTION &&
                         JS_VALUE_GET_OBJ(v)->u.cfunc.c_function.generic == js_typed_array_fill;
                JS_FreeValue(t->ctx, v);
                if (!ok)
                    return fail(t, "an array method other than fill", 0);
                PUSH(((sv){.k = V_FILL, .r = o.r}));
            } else {
                return fail(t, "a property read outside the subset", 0);
            }
            break;
        }

        /* stack */
        case OP_drop: POP(); break;
        case OP_dup: { sv v = st[sp - 1]; PUSH(v); break; }

        /* arithmetic */
        case OP_add: case OP_sub: case OP_mul: case OP_div: case OP_pow:
        case OP_and: case OP_or: case OP_shl: {
            sv y = POP(), x = POP();
            if (x.k != V_NUM || y.k != V_NUM)
                return fail(t, "arithmetic on a value that is not a number, at %d", pos);
            uint16_t d = reg(t);
            int isint = 0;
            kop o;
            switch (op) {
            case OP_add: o = K(K_ADD, d, x.r, y.r); isint = x.isint && y.isint; break;
            case OP_sub: o = K(K_SUB, d, x.r, y.r); isint = x.isint && y.isint; break;
            case OP_mul: o = K(K_MUL, d, x.r, y.r); isint = x.isint && y.isint; break;
            case OP_div: o = K(K_DIV, d, x.r, y.r); break;
            case OP_pow: o = K(K_CALL2, d, x.r, y.r); o.fn = (void *)js_math_pow; break;
            case OP_and: o = K(K_AND, d, x.r, y.r); isint = 1; break;
            case OP_or: o = K(K_OR, d, x.r, y.r); isint = 1; break;
            default: o = K(K_SHL, d, x.r, y.r); isint = 1; break;
            }
            emit(t, o);
            PUSH(num(d, isint));
            break;
        }
        case OP_neg: {
            sv x = POP();
            if (x.k != V_NUM)
                return fail(t, "neg of a value that is not a number", 0);
            uint16_t d = reg(t);
            emit(t, K(K_NEG, d, x.r, 0));
            PUSH(num(d, x.isint));
            break;
        }
        case OP_post_inc: {
            sv x = POP();
            if (x.k != V_NUM || x.isbool)
                return fail(t, "++ of a value that is not a number", 0);
            uint16_t d = reg(t);
            emit(t, K(K_ADD, d, x.r, konst(t, 1)));
            PUSH(x);
            PUSH(num(d, x.isint));
            break;
        }
        case OP_lt: {
            sv y = POP(), x = POP();
            if (x.k != V_NUM || y.k != V_NUM)
                return fail(t, "< of a value that is not a number", 0);
            PUSH(((sv){.k = V_CMP, .ca = x.r, .cb = y.r}));
            break;
        }

        /* control flow */
        case OP_if_false: case OP_if_false8: case OP_if_true: case OP_if_true8: {
            int target = (op == OP_if_false || op == OP_if_true) ? pos + 1 + (int32_t)get_u32(arg) : pos + 1 + (int8_t)arg[0];
            sv c = POP();
            if (cond_jump(t, f, op == OP_if_false || op == OP_if_false8, c, target, st, sp))
                return -1;
            break;
        }
        case OP_goto: case OP_goto8: case OP_goto16: {
            int target = op == OP_goto ? pos + 1 + (int32_t)get_u32(arg)
                       : op == OP_goto16 ? pos + 1 + (int16_t)get_u16(arg) : pos + 1 + (int8_t)arg[0];
            if (target <= pos) {
                if (sp != 0 || f->posmap[target] < 0)
                    return fail(t, "a backward jump with a stack, at %d", pos);
                jump_to(t, f, K_JMP, 0, 0, target);
            } else {
                if (flow(t, f, target, st, sp))
                    return -1;
                jump_to(t, f, K_JMP, 0, 0, target);
            }
            dead = 1;
            break;
        }

        /* arrays */
        case OP_get_array_el: {
            sv i = POP(), a = POP();
            if (a.k != V_ARR || i.k != V_NUM)
                return fail(t, "an element read outside the subset, at %d", pos);
            if (!i.isint)
                return fail(t, "an index not proven an integer, at %d", pos);
            /* Only `a[i] ?? <constant>`: dup, is_undefined_or_null, if_false L, drop, push, L: */
            int p = next;
            if (code[p] != OP_dup || code[p + 1] != OP_is_undefined_or_null)
                return fail(t, "an element read without ??, at %d", pos);
            p += 2;
            int jop = code[p];
            int l;
            if (jop == OP_if_false8) { l = p + 1 + (int8_t)code[p + 1]; p += 2; }
            else if (jop == OP_if_false) { l = p + 1 + (int32_t)get_u32(code + p + 1); p += 5; }
            else return fail(t, "an element read without ??, at %d", pos);
            if (code[p] != OP_drop)
                return fail(t, "an element read without ??, at %d", pos);
            p += 1;
            sv dflt;
            int pop = code[p];
            if (pop >= OP_push_0 && pop <= OP_push_7) dflt = num(konst(t, pop - OP_push_0), 1);
            else if (pop == OP_push_i8) dflt = num(konst(t, (int8_t)code[p + 1]), 1);
            else if (pop == OP_push_const8) { if (value(t, b->cpool[code[p + 1]], &dflt)) return -1; }
            else return fail(t, "a ?? default outside the subset, at %d", pos);
            p += short_opcode_info(pop).size;
            if (p != l)
                return fail(t, "a ?? default outside the subset, at %d", pos);
            uint16_t d = reg(t);
            kop o = K(K_LOADI, d, i.r, dflt.r);
            o.c = a.r;
            emit(t, o);
            PUSH(num(d, 0));
            for (int q = next; q < l; q++)
                f->posmap[q] = t->nops;
            next = l;
            break;
        }
        case OP_put_array_el: {
            sv v = POP(), i = POP(), a = POP();
            if (a.k != V_ARR || i.k != V_NUM || v.k != V_NUM)
                return fail(t, "an element write outside the subset, at %d", pos);
            if (!i.isint)
                return fail(t, "an index not proven an integer, at %d", pos);
            kop o = K(K_STOREI, 0, i.r, v.r);
            o.c = a.r;
            emit(t, o);
            break;
        }

        /* calls */
        case OP_call_method: case OP_tail_call_method: {
            int n = get_u16(arg);
            if (sp < n + 2)
                return fail(t, "a call with a short stack", 0);
            sv *a = &st[sp - n];
            sv fnv = st[sp - n - 1];
            sv res;
            if (fnv.k == V_MATHFN) {
                if (math_call(t, fnv.obj, a, n, &res))
                    return -1;
            } else if (fnv.k == V_FILL && n == 1 && a[0].k == V_NUM) {
                kop o = K(K_FILL, 0, a[0].r, 0);
                o.c = fnv.r;
                o.fn = (void *)kfill;
                emit(t, o);
                res = (sv){.k = V_ARR, .r = fnv.r};
            } else {
                return fail(t, "a method call outside the subset, at %d", pos);
            }
            sp -= n + 2;
            if (op == OP_tail_call_method)
                goto do_return_value_res;
            PUSH(res);
            break;
        do_return_value_res:
            PUSH(res);
            goto do_return;
        }
        case OP_call: case OP_tail_call: case OP_call0: case OP_call1: case OP_call2: case OP_call3: {
            int n = (op == OP_call || op == OP_tail_call) ? get_u16(arg) : op - OP_call0;
            if (sp < n + 1)
                return fail(t, "a call with a short stack", 0);
            sv fnv = st[sp - n - 1];
            if (fnv.k != V_FUNC)
                return fail(t, "a call of a value that is not a JS function, at %d", pos);
            uint16_t r;
            int risint;
            if (translate(t, fnv.obj, &st[sp - n], n, f->depth + 1, NULL, &r, &risint))
                return -1;
            sp -= n + 1;
            PUSH(num(r, risint));
            if (op == OP_tail_call)
                goto do_return;
            break;
        }
        case OP_return:
        do_return: {
            sv v = POP();
            if (v.k != V_NUM || v.isbool)
                return fail(t, "a return of a value that is not a number", 0);
            if (f->inl) {
                if (!v.isint && !f->li->ret_nonint) {
                    f->li->ret_nonint = 1;
                    t->retry = 1;
                }
                emit(t, K(K_MOV, f->ret, v.r, 0));
                int j = emit(t, K(K_JMP, 0, 0, 0));
                f->rets = realloc(f->rets, (f->nrets + 1) * sizeof(int));
                f->rets[f->nrets++] = j;
            } else {
                emit(t, K(K_RET, 0, v.r, 0));
            }
            dead = 1;
            if (op == OP_tail_call || op == OP_tail_call_method)
                next = pos + size;
            break;
        }
        case OP_return_undef:
            if (f->inl)
                return fail(t, "an inlined function that returns undefined", 0);
            emit(t, K(K_RET, 0, konst(t, NAN), 0));
            dead = 1;
            break;
        default:
            return fail(t, "opcode %d is outside the subset", op);
        }
        pos = next;
    }
    if (!dead)
        return fail(t, "the end of the code without a return", 0);
#undef PUSH
#undef POP
    return 0;
}

/* Translate the function `fn` with the arguments `args`. A top level call has `ret == NULL`. */
static int translate(T *t, JSObject *fn, sv *args, int argc, int depth, F *unused, uint16_t *ret, int *ret_isint)
{
    (void)unused;
    if (depth > MAX_DEPTH)
        return fail(t, "inlining deeper than %d", MAX_DEPTH);
    JSFunctionBytecode *b = fn->u.func.function_bytecode;
    if (b->var_count > 256 || argc > 16)
        return fail(t, "too many locals", 0);
    F f;
    memset(&f, 0, sizeof f);
    f.b = b;
    f.var_refs = fn->u.func.var_refs;
    f.argc = argc;
    f.depth = depth;
    f.li = info_of(t, b);
    for (int i = 0; i < argc; i++)
        f.args[i] = args[i];
    for (int i = 0; i < b->var_count; i++)
        f.loc[i] = reg(t);
    f.posmap = malloc((b->byte_code_len + 1) * sizeof(int));
    for (int i = 0; i <= b->byte_code_len; i++)
        f.posmap[i] = -1;
    f.snap = calloc(b->byte_code_len + 1, sizeof(sv *));
    f.snapn = calloc(b->byte_code_len + 1, sizeof(int));
    if (ret) {
        f.inl = 1;
        f.ret = reg(t);
    }
    int r = body(t, &f);
    if (r == 0) {
        for (int i = 0; i < f.npatches; i++) {
            int target = f.posmap[f.patches[i].pos];
            if (target < 0)
                r = fail(t, "a jump to %d that the translation never reached", f.patches[i].pos);
            t->ops[f.patches[i].op].t = (uint32_t)target;
        }
        for (int i = 0; i < f.nrets; i++)
            t->ops[f.rets[i]].t = (uint32_t)t->nops;
        if (ret) {
            *ret = f.ret;
            *ret_isint = !f.li->ret_nonint;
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

typedef struct {
    kfn fn;
    double *regs; /* the constants filled once; the parameters at 0.. */
    karr *arrays;
    int nops, nregs, attempts;
} kernel;

/* Compile the function `fv` for the parameter values `params` (numbers or Float32Arrays). */
static int compile(JSContext *ctx, JSValueConst fv, JSValueConst *params, int n, kernel *out, char *err)
{
    T t;
    for (int attempt = 1;; attempt++) {
        memset(&t, 0, sizeof t);
        t.ctx = ctx;
        static locinfo saved[16];
        static int nsaved;
        if (attempt == 1)
            nsaved = 0;
        memcpy(t.info, saved, sizeof saved);
        t.ninfo = nsaved;
        sv args[16];
        int nnum = 0;
        for (int i = 0; i < n; i++) {
            if (JS_IsNumber(params[i])) {
                uint16_t r = reg(&t);
                t.livein[r] = 1;
                args[i] = num(r, 0);
                nnum++;
            } else if (value(&t, params[i], &args[i])) {
                strcpy(err, t.err);
                return -1;
            }
        }
        if (JS_VALUE_GET_TAG(fv) != JS_TAG_OBJECT || JS_VALUE_GET_OBJ(fv)->class_id != JS_CLASS_BYTECODE_FUNCTION) {
            strcpy(err, "not a JS function");
            return -1;
        }
        int r = translate(&t, JS_VALUE_GET_OBJ(fv), args, n, 0, NULL, NULL, NULL);
        memcpy(saved, t.info, sizeof saved);
        nsaved = t.ninfo;
        if (r) {
            strcpy(err, t.err);
            return -1;
        }
        if (t.retry && attempt < 8)
            continue;
        void *code;
        uint8_t *livein = calloc(t.nregs, 1);
        for (int i = 0; i < t.nregs; i++)
            livein[i] = t.livein[i] != 0;
        out->fn = kjit2_compile(t.ops, t.nops, t.nregs, livein, &code);
        free(livein);
        out->regs = calloc(t.nregs + 1, sizeof(double));
        for (int i = 0; i < t.nregs; i++)
            if (t.livein[i] == 2)
                out->regs[i] = t.constv[i];
        out->arrays = malloc((t.narr + 1) * sizeof(karr));
        memcpy(out->arrays, t.arrs, t.narr * sizeof(karr));
        out->nops = t.nops;
        out->nregs = t.nregs;
        out->attempts = attempt;
        return out->fn ? 0 : -1;
    }
}

/* The harness. */

static double now_ms(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1e3 + ts.tv_nsec / 1e6;
}

static JSValue kobj;

static JSValue get(JSContext *ctx, const char *name)
{
    return JS_GetPropertyStr(ctx, kobj, name);
}

static JSValue call0(JSContext *ctx, const char *name)
{
    JSValue f = get(ctx, name);
    JSValue r = JS_Call(ctx, f, JS_UNDEFINED, 0, NULL);
    JS_FreeValue(ctx, f);
    return r;
}

static int64_t sum(JSContext *ctx, const char *name)
{
    JSValue r = call0(ctx, name);
    int64_t v = 0;
    JS_ToInt64(ctx, &v, r);
    JS_FreeValue(ctx, r);
    return v;
}

static int cmp_double(const void *a, const void *b)
{
    double x = *(const double *)a, y = *(const double *)b;
    return x < y ? -1 : x > y;
}

static double median(double *v, int n)
{
    qsort(v, n, sizeof(double), cmp_double);
    return v[n / 2];
}

static void report(const char *name, kernel *k, double js, double jit, int64_t want, int64_t got)
{
    printf("%-8s ops=%-4d regs=%-4d attempts=%d  quickjs %8.3f ms  jit %7.3f ms  %5.1fx  checksum %s (%lld %lld)\n",
           name, k->nops, k->nregs, k->attempts, js, jit, js / jit, want == got ? "same" : "DIFFERENT", (long long)want,
           (long long)got);
}

int main(int argc, char **argv)
{
    int reps = argc > 1 ? atoi(argv[1]) : 5;
    JSRuntime *rt = JS_NewRuntime();
    JSContext *ctx = JS_NewContext(rt);
    size_t len;
    FILE *fp = fopen("js/kernels.mjs", "rb");
    char *src = NULL;
    if (fp) {
        fseek(fp, 0, SEEK_END);
        len = (size_t)ftell(fp);
        fseek(fp, 0, SEEK_SET);
        src = malloc(len + 1);
        len = fread(src, 1, len, fp);
        src[len] = 0;
        fclose(fp);
    }
    if (!src) {
        fprintf(stderr, "run from spikes/kernels: js/kernels.mjs not found\n");
        return 1;
    }
    JSValue m = JS_Eval(ctx, src, len, "kernels.mjs", JS_EVAL_TYPE_MODULE);
    if (JS_IsException(m)) {
        JSValue e = JS_GetException(ctx);
        const char *s = JS_ToCString(ctx, e);
        fprintf(stderr, "%s\n", s);
        return 1;
    }
    JS_FreeValue(ctx, m);
    JSContext *c1;
    while (JS_ExecutePendingJob(rt, &c1) > 0) {
    }
    JSValue g = JS_GetGlobalObject(ctx);
    kobj = JS_GetPropertyStr(ctx, g, "K");
    JS_FreeValue(ctx, g);
    char err[256];
    double times_js[64], times_jit[64];

    /* project() */
    {
        kernel k = {0};
        JSValue fn = get(ctx, "project");
        if (compile(ctx, fn, NULL, 0, &k, err)) {
            printf("project: not compiled: %s\n", err);
        } else {
            JS_FreeValue(ctx, call0(ctx, "seed"));
            JS_FreeValue(ctx, call0(ctx, "project"));
            int64_t want = sum(ctx, "sumProject");
            JS_FreeValue(ctx, call0(ctx, "seed"));
            k.fn(k.regs, k.arrays);
            int64_t got = sum(ctx, "sumProject");
            for (int i = 0; i < reps; i++) {
                double t0 = now_ms();
                JS_FreeValue(ctx, call0(ctx, "project"));
                times_js[i] = now_ms() - t0;
                t0 = now_ms();
                k.fn(k.regs, k.arrays);
                times_jit[i] = now_ms() - t0;
            }
            report("project", &k, median(times_js, reps), median(times_jit, reps), want, got);
        }
        JS_FreeValue(ctx, fn);
    }

    /* advect(red, red0, 1, 0.9945) */
    {
        kernel k = {0};
        JSValue fn = get(ctx, "advect");
        JSValue p[4] = {get(ctx, "red"), get(ctx, "red0"), JS_NewFloat64(ctx, 1), JS_NewFloat64(ctx, 0.9945)};
        if (compile(ctx, fn, p, 4, &k, err)) {
            printf("advect: not compiled: %s\n", err);
        } else {
            JS_FreeValue(ctx, call0(ctx, "seed"));
            JSValue r = JS_Call(ctx, fn, JS_UNDEFINED, 4, p);
            JS_FreeValue(ctx, r);
            int64_t want = sum(ctx, "sumRed");
            JS_FreeValue(ctx, call0(ctx, "seed"));
            k.regs[0] = 1;
            k.regs[1] = 0.9945;
            k.fn(k.regs, k.arrays);
            int64_t got = sum(ctx, "sumRed");
            for (int i = 0; i < reps; i++) {
                double t0 = now_ms();
                JS_FreeValue(ctx, JS_Call(ctx, fn, JS_UNDEFINED, 4, p));
                times_js[i] = now_ms() - t0;
                t0 = now_ms();
                k.regs[0] = 1;
                k.regs[1] = 0.9945;
                k.fn(k.regs, k.arrays);
                times_jit[i] = now_ms() - t0;
            }
            report("advect", &k, median(times_js, reps), median(times_jit, reps), want, got);
        }
        for (int i = 0; i < 4; i++)
            JS_FreeValue(ctx, p[i]);
        JS_FreeValue(ctx, fn);
    }

    /* plasma(x, y, t) and torus(x, y, t), one call per pixel as tui's drawShader does */
    const char *shaders[] = {"plasma", "torus"};
    JSValue outv = get(ctx, "out");
    JSObject *outp = JS_VALUE_GET_OBJ(outv);
    int W = 200, H = 120;
    for (int s = 0; s < 2; s++) {
        kernel k = {0};
        JSValue fn = get(ctx, shaders[s]);
        JSValue p[3] = {JS_NewFloat64(ctx, 0), JS_NewFloat64(ctx, 0), JS_NewFloat64(ctx, 1.25)};
        if (compile(ctx, fn, p, 3, &k, err)) {
            printf("%s: not compiled: %s\n", shaders[s], err);
        } else {
            JSValue frame = get(ctx, "frame");
            JSValue fa[2] = {fn, JS_NewFloat64(ctx, 1.25)};
            JS_FreeValue(ctx, JS_Call(ctx, frame, JS_UNDEFINED, 2, fa));
            int64_t want = sum(ctx, "sumOut");
            for (int i = 0; i < reps + 1; i++) {
                double t0 = now_ms();
                if (i > 0)
                    JS_FreeValue(ctx, JS_Call(ctx, frame, JS_UNDEFINED, 2, fa));
                double tj = now_ms() - t0;
                t0 = now_ms();
                int32_t *o = outp->u.array.u.int32_ptr;
                for (int y = 0; y < H; y++)
                    for (int x = 0; x < W; x++) {
                        k.regs[0] = x;
                        k.regs[1] = y;
                        k.regs[2] = 1.25;
                        o[y * W + x] = (int32_t)k.fn(k.regs, k.arrays);
                    }
                double tk = now_ms() - t0;
                if (i > 0) {
                    times_js[i - 1] = tj;
                    times_jit[i - 1] = tk;
                }
            }
            int64_t got = sum(ctx, "sumOut");
            report(shaders[s], &k, median(times_js, reps), median(times_jit, reps), want, got);
            JS_FreeValue(ctx, frame);
        }
        for (int i = 0; i < 3; i++)
            JS_FreeValue(ctx, p[i]);
        JS_FreeValue(ctx, fn);
    }
    JS_FreeValue(ctx, outv);

    /* Functions outside the subset: each must be refused. */
    {
        JS_FreeValue(ctx, call0(ctx, "patchSin"));
        JSValue refused = get(ctx, "refused");
        JSPropertyEnum *props;
        uint32_t np;
        JS_GetOwnPropertyNames(ctx, &props, &np, refused, JS_GPN_STRING_MASK);
        int compiled = 0;
        for (uint32_t i = 0; i < np; i++) {
            JSValue fn = JS_GetProperty(ctx, refused, props[i].atom);
            const char *name = JS_AtomToCString(ctx, props[i].atom);
            JSValue p[1] = {JS_NewFloat64(ctx, 0.5)};
            kernel k = {0};
            err[0] = 0;
            if (compile(ctx, fn, p, 1, &k, err) == 0) {
                printf("refused  %-14s COMPILED (must not)\n", name);
                compiled++;
            } else {
                printf("refused  %-14s %s\n", name, err);
            }
            JS_FreeCString(ctx, name);
            JS_FreeValue(ctx, fn);
        }
        printf("refused: %u functions, %d compiled by mistake\n", np, compiled);
        js_free_prop_enum(ctx, props, np);
        JS_FreeValue(ctx, refused);
    }
    JS_FreeValue(ctx, kobj);
    JS_FreeContext(ctx);
    JS_FreeRuntime(rt);
    return 0;
}
