/* The code generator of the JIT on SLJIT (KVIK-61): VM registers get CPU float registers by a linear scan over live
   ranges (saved registers for ranges that cross a call), and min, max, ToInt32, and the bit ops run inline with the
   exact JS semantics. IR_CALL1, IR_CALL2, and IR_FILL call C helpers. Each loop head polls for interrupts as the
   interpreter does at a backward jump. An exit stores the registers that the interpreter reads, and returns IR_BAIL.

   S0 holds the irenv and S1 its registers. The code returns a status; IR_RET leaves its value in env->ret. */

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "sljitLir.h"

#include "ir.h"

typedef struct {
    sljit_s32 r;
    sljit_sw w;
} opnd;

_Static_assert(sizeof(irarr) % sizeof(sljit_sw) == 0, "IR_ASET moves an irarr in words");
_Static_assert(SLJIT_NUMBER_OF_FLOAT_REGISTERS <= IR_SAVE_SLOTS, "the save area holds every scratch float register");

#define ARRAY(slot) ((sljit_sw)offsetof(irenv, arrays) + (sljit_sw)(slot) * (sljit_sw)sizeof(irarr))

typedef struct {
    struct sljit_compiler *c;
    sljit_s32 *loc;            /* CPU float register of each VM register, or 0: memory */
    struct sljit_label *stop, *bail, *slow, *poll; /* the shared exits and subroutines */
} ctx;

static opnd V(ctx *x, uint16_t v)
{
    if (x->loc[v])
        return (opnd){x->loc[v], 0};
    return (opnd){SLJIT_MEM1(SLJIT_S1), (sljit_sw)v * 8};
}

#define O(o) (o).r, (o).w

static int is_call(uint32_t k)
{
    return k == IR_CALL1 || k == IR_CALL2 || k == IR_FILL || k == IR_LOADA;
}

static int is_jump(uint32_t k)
{
    return k == IR_JMP || k == IR_JFALSE || k == IR_JNOT;
}

/* The weight of a use at each op: 10 per enclosing loop, up to 10^4. A loop is [t, k] for a backward jump at k. */
static int *loop_weights(const irop *ops, size_t n)
{
    int *w = ir_must(malloc((n + 1) * sizeof(int)));
    for (size_t i = 0; i <= n; i++)
        w[i] = 1;
    for (size_t k = 0; k < n; k++)
        if (is_jump(ops[k].kind) && ops[k].t <= k)
            for (size_t i = ops[k].t; i <= k; i++)
                if (w[i] < 10000)
                    w[i] *= 10;
    return w;
}

/* The VM registers that an op reads and writes. */
static int uses(const irop *o, uint16_t *out)
{
    switch (o->kind) {
    case IR_MOV: case IR_NEG: case IR_ABS: case IR_CALL1: case IR_LOADJ: case IR_LOADA:
        out[0] = o->d; out[1] = o->a; return 2;
    case IR_ADD: case IR_SUB: case IR_MUL: case IR_DIV: case IR_CALL2:
    case IR_MIN: case IR_MAX: case IR_AND: case IR_OR: case IR_SHL:
    case IR_XOR: case IR_SAR: case IR_SHR: case IR_IMUL: case IR_LOADI: case IR_CHAR:
        out[0] = o->d; out[1] = o->a; out[2] = o->b; return 3;
    case IR_LEN: out[0] = o->d; return 1;
    case IR_STOREI: case IR_STOREJ: out[0] = o->a; out[1] = o->b; return 2;
    case IR_FILL: out[0] = o->a; return 1;
    case IR_JNOT: out[0] = o->a; out[1] = o->b; return 2;
    case IR_JFALSE: case IR_RET: out[0] = o->a; return 1;
    default: return 0;
    }
}

typedef struct {
    int start, end, weight, crosses;
    uint16_t v;
} range;

static int by_start(const void *a, const void *b)
{
    return ((const range *)a)->start - ((const range *)b)->start;
}

/* Whether an op of this kind may leave for the interpreter: at exit t of the op, or by a bail (exit 0). */
static int may_exit(uint32_t kind)
{
    return kind == IR_LEAVE || kind == IR_LOADJ || kind == IR_STOREJ;
}

/* The exit of op o, or NULL: an exit reads its registers there. */
static const irexit *exit_of(const irop *o, const irexit *exits)
{
    return may_exit(o->kind) && o->t ? &exits[o->t] : NULL;
}

/* Linear scan: assign CPU float registers to VM registers. */
static void allocate(const irop *ops, size_t n, const int *lw, int nregs, const uint8_t *livein, const irexit *exits,
                     sljit_s32 *loc, int *nscratch, int *nsaved)
{
    int *first = ir_must(malloc(nregs * sizeof(int) + 1)), *last = ir_must(malloc(nregs * sizeof(int) + 1));
    int *weight = ir_must(calloc(nregs + 1, sizeof(int)));
    range *rs = ir_must(malloc(nregs * sizeof(range) + 1));
    range **holder = ir_must(calloc(SLJIT_NUMBER_OF_FLOAT_REGISTERS, sizeof(range *)));
    for (int v = 0; v < nregs; v++) {
        first[v] = livein[v] ? 0 : INT32_MAX;
        last[v] = -1;
    }
    for (size_t k = 0; k < n; k++) {
        uint16_t u[3];
        int m = uses(&ops[k], u);
        const irexit *e = exit_of(&ops[k], exits);
        for (int i = 0; i < m + (e ? e->n : 0); i++) {
            uint16_t v = i < m ? u[i] : e->regs[i - m];
            if ((int)k < first[v]) first[v] = (int)k;
            if ((int)k > last[v]) last[v] = (int)k;
            /* an exit is rare: its reads do not make a value worth a register */
            if (i < m)
                weight[v] += lw[k];
        }
    }
    /* A value that lives into a loop lives through the whole loop: one from before its head, or from before op 0, which
       a loop may start at. */
    for (int changed = 1; changed;) {
        changed = 0;
        for (size_t k = 0; k < n; k++) {
            if (!(is_jump(ops[k].kind) && ops[k].t <= k))
                continue;
            int ls = (int)ops[k].t, le = (int)k;
            for (int v = 0; v < nregs; v++) {
                if (last[v] < 0)
                    continue;
                int inside = last[v] >= ls && first[v] <= le;
                if (inside && (first[v] < ls || livein[v]) && last[v] < le) {
                    last[v] = le;
                    changed = 1;
                }
            }
        }
    }
    int nr = 0;
    for (int v = 0; v < nregs; v++) {
        /* a value that lives out (a written field) stays in memory, where the caller reads it at the end */
        if (last[v] < 0 || (livein[v] & 4))
            continue;
        /* A call clobbers the scratch registers: v survives each call from its first op (a live-in v starts before
           op 0) to before its last use, except the call that writes v. */
        int crosses = 0;
        for (int k = first[v]; k < last[v]; k++)
            if (is_call(ops[k].kind) && (ops[k].kind == IR_FILL || ops[k].d != v)) {
                crosses = 1;
                break;
            }
        rs[nr++] = (range){first[v], last[v], weight[v], crosses, (uint16_t)v};
    }
    qsort(rs, nr, sizeof(range), by_start);

    /* Pools: saved float registers FS0.., scratch FR2.. (FR0 and FR1 stay temporaries). */
    int saved_max = SLJIT_NUMBER_OF_SAVED_FLOAT_REGISTERS;
    int scratch_max = SLJIT_NUMBER_OF_FLOAT_REGISTERS - saved_max - 2;
    int used_saved = 0, used_scratch = 0;
    for (int i = 0; i < nr; i++) {
        range *r = &rs[i];
        /* Free the registers whose range ended. */
        for (int s = 0; s < SLJIT_NUMBER_OF_FLOAT_REGISTERS; s++)
            if (holder[s] && holder[s]->end < r->start)
                holder[s] = NULL;
        /* A range with no call prefers a scratch register, and keeps the saved ones for those that need them. */
        int pick = -1, lim = r->crosses ? saved_max : saved_max + scratch_max;
        for (int s = 0; s < lim && pick < 0; s++) {
            int at = r->crosses ? s : (s + saved_max) % lim;
            if (!holder[at])
                pick = at;
        }
        if (pick < 0) {
            /* Evict the lightest holder this range may use, if it is lighter. */
            int victim = -1;
            for (int s = 0; s < lim; s++)
                if (holder[s] && (victim < 0 || holder[s]->weight < holder[victim]->weight))
                    victim = s;
            if (victim >= 0 && holder[victim]->weight < r->weight) {
                loc[holder[victim]->v] = 0;
                pick = victim;
            }
        }
        if (pick < 0)
            continue;
        holder[pick] = r;
        if (pick < saved_max) {
            loc[r->v] = SLJIT_FS(pick);
            if (pick + 1 > used_saved) used_saved = pick + 1;
        } else {
            loc[r->v] = SLJIT_FR(2 + pick - saved_max);
            if (pick - saved_max + 1 > used_scratch) used_scratch = pick - saved_max + 1;
        }
    }
    *nscratch = 2 + used_scratch;
    *nsaved = used_saved;
    free(holder);
    free(rs);
    free(first);
    free(last);
    free(weight);
}

/* ToInt32 of `src` into R0, sign-extended, with R1, R2, and FR0 as temporaries. The 64-bit truncation is exact below 2^63;
   x86 gives INT64_MIN for NaN and larger values and arm64 saturates, both r ^ (r >> 63) == INT64_MAX: those take the
   shared slow path, which reads the value in FR0. */
static void to_int32(ctx *x, opnd src)
{
    struct sljit_compiler *c = x->c;
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(src));
    sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, SLJIT_FR0, 0);
    sljit_emit_op2(c, SLJIT_ASHR, SLJIT_R1, 0, SLJIT_R0, 0, SLJIT_IMM, 63);
    sljit_emit_op2(c, SLJIT_XOR, SLJIT_R1, 0, SLJIT_R1, 0, SLJIT_R0, 0);
    struct sljit_jump *fits = sljit_emit_cmp(c, SLJIT_NOT_EQUAL, SLJIT_R1, 0, SLJIT_IMM, INT64_MAX);
    sljit_set_label(sljit_emit_jump(c, SLJIT_FAST_CALL), x->slow);
    sljit_set_label(fits, sljit_emit_label(c));
    sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R0, 0, SLJIT_R0, 0);
}

/* The slow path of ToInt32, once per function: |x| >= 2^63 gives (mantissa << exponent) mod 2^32 from the bits of
   FR0, into R0, and so does NaN, whose exponent shifts past 32: 0. Uses R1 and R2. */
static void to_int32_slow(ctx *x)
{
    struct sljit_compiler *c = x->c;
    x->slow = sljit_emit_label(c);
    sljit_emit_op_dst(c, SLJIT_FAST_ENTER, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, link));
    sljit_emit_op1(c, SLJIT_MOV, SLJIT_R0, 0, SLJIT_IMM, 0);
    sljit_emit_fcopy(c, SLJIT_COPY_FROM_F64, SLJIT_FR0, SLJIT_R1);
    sljit_emit_op2(c, SLJIT_LSHR, SLJIT_R2, 0, SLJIT_R1, 0, SLJIT_IMM, 52);
    sljit_emit_op2(c, SLJIT_AND, SLJIT_R2, 0, SLJIT_R2, 0, SLJIT_IMM, 0x7ff);
    sljit_emit_op2(c, SLJIT_SUB, SLJIT_R2, 0, SLJIT_R2, 0, SLJIT_IMM, 1075);
    struct sljit_jump *zero = sljit_emit_cmp(c, SLJIT_SIG_GREATER_EQUAL, SLJIT_R2, 0, SLJIT_IMM, 32);
    sljit_emit_op2(c, SLJIT_AND, SLJIT_R0, 0, SLJIT_R1, 0, SLJIT_IMM, (sljit_sw)0xfffffffffffffLL);
    sljit_emit_op2(c, SLJIT_OR, SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_IMM, (sljit_sw)0x10000000000000LL);
    sljit_emit_op2(c, SLJIT_SHL, SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_R2, 0);
    struct sljit_jump *positive = sljit_emit_cmp(c, SLJIT_SIG_GREATER_EQUAL, SLJIT_R1, 0, SLJIT_IMM, 0);
    sljit_emit_op2(c, SLJIT_SUB, SLJIT_R0, 0, SLJIT_IMM, 0, SLJIT_R0, 0);
    struct sljit_label *done = sljit_emit_label(c);
    sljit_set_label(positive, done);
    sljit_set_label(zero, done);
    sljit_emit_op_src(c, SLJIT_FAST_RETURN, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, link));
}

/* JS min (is_max = 0) or max of two values into `d`: NaN wins, and min(0, -0) is -0, max(0, -0) is 0. */
static void min_max(ctx *x, opnd d, opnd a, opnd b, int is_max)
{
    struct sljit_compiler *c = x->c;
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR1, 0, O(b));
    /* min: take a when a < b; max: take a when a > b. */
    struct sljit_jump *take_a = sljit_emit_fcmp(c, is_max ? SLJIT_ORDERED_GREATER : SLJIT_ORDERED_LESS,
                                                SLJIT_FR0, 0, SLJIT_FR1, 0);
    struct sljit_jump *take_b = sljit_emit_fcmp(c, is_max ? SLJIT_ORDERED_LESS : SLJIT_ORDERED_GREATER,
                                                SLJIT_FR0, 0, SLJIT_FR1, 0);
    /* NaN: the first NaN, bits unchanged, as js_math_min_max. */
    struct sljit_jump *a_nan = sljit_emit_fcmp(c, SLJIT_UNORDERED, SLJIT_FR0, 0, SLJIT_FR0, 0);
    struct sljit_jump *b_nan = sljit_emit_fcmp(c, SLJIT_UNORDERED, SLJIT_FR1, 0, SLJIT_FR1, 0);
    /* Equal: the sign bits decide, OR for min and AND for max. */
    sljit_emit_fcopy(c, SLJIT_COPY_FROM_F64, SLJIT_FR0, SLJIT_R1);
    sljit_emit_fcopy(c, SLJIT_COPY_FROM_F64, SLJIT_FR1, SLJIT_R2);
    sljit_emit_op2(c, is_max ? SLJIT_AND : SLJIT_OR, SLJIT_R1, 0, SLJIT_R1, 0, SLJIT_R2, 0);
    sljit_emit_fcopy(c, SLJIT_COPY_TO_F64, SLJIT_FR0, SLJIT_R1);
    struct sljit_jump *done1 = sljit_emit_jump(c, SLJIT_JUMP);
    struct sljit_label *b_label = sljit_emit_label(c);
    sljit_set_label(take_b, b_label);
    sljit_set_label(b_nan, b_label);
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, SLJIT_FR1, 0);
    struct sljit_label *done = sljit_emit_label(c);
    sljit_set_label(take_a, done);
    sljit_set_label(a_nan, done);
    sljit_set_label(done1, done);
    sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_FR0, 0);
}

/* log2 of the size of an element of each IRA_ type. */
static const uint8_t elem_shift[] = {
    [IRA_F32] = 2, [IRA_I32] = 2, [IRA_F64] = 3, [IRA_U8] = 0, [IRA_I8] = 0,
    [IRA_U16] = 1, [IRA_I16] = 1, [IRA_U32] = 2, [IRA_U8C] = 0,
};

/* ToUint8Clamp of `src` into R3, as JS_ToUint8ClampFree: NaN and below 0 give 0, above 255 gives 255, else the
   nearest integer, ties to even: x + 2^52 - 2^52 rounds so below 2^52. Uses FR0 and FR1. */
static void to_uint8_clamp(ctx *x, opnd src)
{
    struct sljit_compiler *c = x->c;
    sljit_emit_op1(c, SLJIT_MOV, SLJIT_R3, 0, SLJIT_IMM, 0);
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(src));
    sljit_emit_fset64(c, SLJIT_FR1, 0.0);
    struct sljit_jump *low = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_LESS_EQUAL, SLJIT_FR0, 0, SLJIT_FR1, 0);
    sljit_emit_op1(c, SLJIT_MOV, SLJIT_R3, 0, SLJIT_IMM, 255);
    sljit_emit_fset64(c, SLJIT_FR1, 255.0);
    struct sljit_jump *high = sljit_emit_fcmp(c, SLJIT_ORDERED_GREATER, SLJIT_FR0, 0, SLJIT_FR1, 0);
    sljit_emit_fset64(c, SLJIT_FR1, 4503599627370496.0);
    sljit_emit_fop2(c, SLJIT_ADD_F64, SLJIT_FR0, 0, SLJIT_FR0, 0, SLJIT_FR1, 0);
    sljit_emit_fop2(c, SLJIT_SUB_F64, SLJIT_FR0, 0, SLJIT_FR0, 0, SLJIT_FR1, 0);
    sljit_emit_fop1(c, SLJIT_CONV_S32_FROM_F64, SLJIT_R3, 0, SLJIT_FR0, 0);
    struct sljit_label *done = sljit_emit_label(c);
    sljit_set_label(low, done);
    sljit_set_label(high, done);
}

/* The length of an array into R2. */
static void array_len(ctx *x, uint16_t slot)
{
    sljit_emit_op1(x->c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_MEM1(SLJIT_S0), ARRAY(slot) + (sljit_sw)sizeof(float *));
}

/* Element `idx` of the array of slot: its pointer into R1 and the index into R0. Only an integral index in range is an
   element (NaN, 1.5, -0.5, and the infinities are not): the two jumps go where the access does not happen. */
static void element(ctx *x, uint16_t slot, opnd idx, struct sljit_jump **frac, struct sljit_jump **out)
{
    struct sljit_compiler *c = x->c;
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_S0), ARRAY(slot));
    array_len(x, slot);
    sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, O(idx));
    sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, SLJIT_FR1, 0, SLJIT_R0, 0);
    *frac = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_NOT_EQUAL, SLJIT_FR1, 0, O(idx));
    *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, SLJIT_R2, 0);
}

/* d = the element at R1 + (R0 << shift) of a typed array of type ty, which element() checked. */
static void load_typed(ctx *x, int ty, opnd d)
{
    struct sljit_compiler *c = x->c;
    sljit_s32 at = SLJIT_MEM2(SLJIT_R1, SLJIT_R0);
    sljit_sw shift = elem_shift[ty];
    switch (ty) {
    case IRA_F32:
        sljit_emit_fop1(c, SLJIT_MOV_F32, SLJIT_FR0, 0, at, shift);
        sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_F32, O(d), SLJIT_FR0, 0);
        break;
    case IRA_F64:
        sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), at, shift);
        break;
    case IRA_U32:
        /* above 2^31 a Uint32 element is a positive double */
        sljit_emit_op1(c, SLJIT_MOV_U32, SLJIT_R3, 0, at, shift);
        sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, O(d), SLJIT_R3, 0);
        break;
    default: {
        static const sljit_s32 load[] = {
            [IRA_I32] = SLJIT_MOV_S32, [IRA_U8] = SLJIT_MOV_U8, [IRA_I8] = SLJIT_MOV_S8,
            [IRA_U16] = SLJIT_MOV_U16, [IRA_I16] = SLJIT_MOV_S16, [IRA_U8C] = SLJIT_MOV_U8,
        };
        sljit_emit_op1(c, load[ty], SLJIT_R3, 0, at, shift);
        sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R3, 0);
        break;
    }
    }
}

/* Leave for the interpreter at exit e of op o: the registers of the exit go to memory, where the interpreter reads them. */
static void take_exit(ctx *x, const irop *o, const irexit *exits)
{
    struct sljit_compiler *c = x->c;
    const irexit *e = exit_of(o, exits);
    for (int i = 0; e && i < e->n; i++)
        if (x->loc[e->regs[i]])
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_MEM1(SLJIT_S1), (sljit_sw)e->regs[i] * 8, x->loc[e->regs[i]], 0);
    sljit_emit_op1(c, SLJIT_MOV32, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, exit), SLJIT_IMM, (sljit_sw)o->t);
    sljit_set_label(sljit_emit_jump(c, SLJIT_JUMP), x->bail);
}

/* The interrupt poll at a loop head: decrement the counter, and when it reaches 0, fast-call the shared poll, and
   leave with IR_STOP when it says so. The branch to the stop is here, after the return of the call: a jump out of the
   subroutine would leave its return address on a shadow stack (CET, GCS). */
static void poll(ctx *x)
{
    struct sljit_compiler *c = x->c;
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R0, 0, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, counter));
    sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_R0), 0);
    sljit_emit_op2(c, SLJIT_SUB32, SLJIT_R1, 0, SLJIT_R1, 0, SLJIT_IMM, 1);
    sljit_emit_op1(c, SLJIT_MOV32, SLJIT_MEM1(SLJIT_R0), 0, SLJIT_R1, 0);
    struct sljit_jump *go = sljit_emit_cmp(c, SLJIT_SIG_GREATER | SLJIT_32, SLJIT_R1, 0, SLJIT_IMM, 0);
    sljit_set_label(sljit_emit_jump(c, SLJIT_FAST_CALL), x->poll);
    sljit_set_label(sljit_emit_cmp(c, SLJIT_NOT_EQUAL | SLJIT_32, SLJIT_R0, 0, SLJIT_IMM, 0), x->stop);
    sljit_set_label(go, sljit_emit_label(c));
}

/* The shared poll: the scratch float registers wait in the save area after the VM registers. Returns the result of the
   poll in R0: non-zero to stop. */
static void poll_shared(ctx *x, int nregs, int fscratch)
{
    struct sljit_compiler *c = x->c;
    x->poll = sljit_emit_label(c);
    sljit_emit_op_dst(c, SLJIT_FAST_ENTER, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, link));
    for (int r = 2; r < fscratch; r++)
        sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_MEM1(SLJIT_S1), (sljit_sw)(nregs + r) * 8, SLJIT_FR(r), 0);
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R0, 0, SLJIT_S0, 0);
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, poll));
    sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS1(W, P), SLJIT_R1, 0);
    for (int r = 2; r < fscratch; r++)
        sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR(r), 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)(nregs + r) * 8);
    sljit_emit_op_src(c, SLJIT_FAST_RETURN, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, link));
}

int kj_codegen(const irop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type, const irexit *exits,
               irfn *fn, size_t *size)
{
    ctx x;
    memset(&x, 0, sizeof x);
    int fscratch, fsaved, status = IR_NO_EXEC;
    struct sljit_compiler *c = x.c = ir_must(sljit_create_compiler(NULL));
    int *lw = loop_weights(ops, n);
    x.loc = ir_must(calloc(nregs + 1, sizeof(sljit_s32)));
    struct sljit_label **labels = ir_must(calloc(n + 1, sizeof *labels));
    struct sljit_jump **jumps = ir_must(calloc(n + 1, sizeof *jumps));
    char *target = ir_must(calloc(n + 1, 1)); /* 1: a jump target, 2: a loop head */
    allocate(ops, n, lw, nregs, livein, exits, x.loc, &fscratch, &fsaved);
    for (size_t k = 0; k < n; k++)
        if (is_jump(ops[k].kind))
            target[ops[k].t] |= ops[k].t <= k ? 2 : 1;

    sljit_emit_enter(c, 0, SLJIT_ARGS1(32, P), 4 | SLJIT_ENTER_FLOAT(fscratch), 2 | SLJIT_ENTER_FLOAT(fsaved), 0);
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_S1, 0, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, regs));
    for (int v = 0; v < nregs; v++)
        if (livein[v] && x.loc[v])
            sljit_emit_fop1(c, SLJIT_MOV_F64, x.loc[v], 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)v * 8);
    /* The shared exits and subroutines come first, so each use sets its label at once. */
    int loops = 0, bails = 0, ints = 0;
    for (size_t k = 0; k < n; k++) {
        uint32_t kd = ops[k].kind;
        loops |= (target[k] & 2) != 0;
        bails |= may_exit(kd);
        ints |= (kd >= IR_AND && kd <= IR_IMUL) ||
                (kd == IR_STOREI && arr_type[ops[k].c] != IRA_F32 && arr_type[ops[k].c] != IRA_F64 && arr_type[ops[k].c] != IRA_U8C);
    }
    struct sljit_jump *body = sljit_emit_jump(c, SLJIT_JUMP);
    if (loops) {
        x.stop = sljit_emit_label(c);
        sljit_emit_return(c, SLJIT_MOV32, SLJIT_IMM, IR_STOP);
        poll_shared(&x, nregs, fscratch);
    }
    if (bails) {
        x.bail = sljit_emit_label(c);
        sljit_emit_return(c, SLJIT_MOV32, SLJIT_IMM, IR_BAIL);
    }
    if (ints)
        to_int32_slow(&x);
    sljit_set_label(body, sljit_emit_label(c));

    for (size_t k = 0; k < n; k++) {
        const irop *o = &ops[k];
        if (target[k])
            labels[k] = sljit_emit_label(c);
        if (target[k] & 2)
            poll(&x);
        opnd d = V(&x, o->d), a = V(&x, o->a), b = V(&x, o->b);
        switch (o->kind) {
        case IR_MOV:
            if (!(d.r == a.r && d.w == a.w))
                sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), O(a));
            break;
        case IR_ADD: sljit_emit_fop2(c, SLJIT_ADD_F64, O(d), O(a), O(b)); break;
        case IR_SUB: sljit_emit_fop2(c, SLJIT_SUB_F64, O(d), O(a), O(b)); break;
        case IR_MUL: sljit_emit_fop2(c, SLJIT_MUL_F64, O(d), O(a), O(b)); break;
        case IR_DIV: sljit_emit_fop2(c, SLJIT_DIV_F64, O(d), O(a), O(b)); break;
        case IR_NEG: sljit_emit_fop1(c, SLJIT_NEG_F64, O(d), O(a)); break;
        case IR_ABS: sljit_emit_fop1(c, SLJIT_ABS_F64, O(d), O(a)); break;
        case IR_MIN: min_max(&x, d, a, b, 0); break;
        case IR_MAX: min_max(&x, d, a, b, 1); break;
        case IR_AND: case IR_OR: case IR_XOR: case IR_SHL: case IR_SAR: case IR_SHR: case IR_IMUL:
            /* b into R3 (the shift register of x86-64), a into R0 */
            to_int32(&x, b);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_R3, 0, SLJIT_R0, 0);
            to_int32(&x, a);
            switch (o->kind) {
            case IR_SHL: case IR_SAR: case IR_SHR:
                /* The M shifts take the count mod 32. */
                sljit_emit_op2(c, o->kind == IR_SHL ? SLJIT_MSHL32 : o->kind == IR_SAR ? SLJIT_MASHR32 : SLJIT_MLSHR32,
                               SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_R3, 0);
                break;
            case IR_IMUL:
                sljit_emit_op2(c, SLJIT_MUL32, SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_R3, 0);
                break;
            default:
                sljit_emit_op2(c, o->kind == IR_AND ? SLJIT_AND32 : o->kind == IR_OR ? SLJIT_OR32 : SLJIT_XOR32,
                               SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_R3, 0);
                break;
            }
            if (o->kind == IR_SHR) {
                /* >>> gives an unsigned 32-bit value */
                sljit_emit_op1(c, SLJIT_MOV_U32, SLJIT_R0, 0, SLJIT_R0, 0);
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, O(d), SLJIT_R0, 0);
            } else {
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R0, 0);
            }
            break;
        case IR_CALL1:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS1(F64, F64), SLJIT_IMM, (sljit_sw)o->fn);
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_RETURN_FREG, 0);
            break;
        case IR_CALL2:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR1, 0, O(b));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS2(F64, F64, F64), SLJIT_IMM, (sljit_sw)o->fn);
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_RETURN_FREG, 0);
            break;
        case IR_LOADI: {
            /* d = arrays[c][a], or regs[b] when a is not an element: undefined, and the ?? default */
            struct sljit_jump *frac, *out;
            element(&x, o->c, a, &frac, &out);
            load_typed(&x, arr_type[o->c], d);
            struct sljit_jump *done = sljit_emit_jump(c, SLJIT_JUMP);
            struct sljit_label *dflt = sljit_emit_label(c);
            sljit_set_label(out, dflt);
            sljit_set_label(frac, dflt);
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), O(b));
            sljit_set_label(done, sljit_emit_label(c));
            break;
        }
        case IR_LEAVE:
            take_exit(&x, o, exits);
            break;
        case IR_CHAR: {
            /* ToIntegerOrInfinity of the index: the conversion truncates, and a NaN index reads element 0; an index
               past the range of the conversion is out of the string */
            sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_S0), ARRAY(o->c));
            array_len(&x, o->c);
            sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, O(a));
            struct sljit_jump *number = sljit_emit_fcmp(c, SLJIT_ORDERED, O(a), O(a));
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_R0, 0, SLJIT_IMM, 0);
            sljit_set_label(number, sljit_emit_label(c));
            struct sljit_jump *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, SLJIT_R2, 0);
            int wide = arr_type[o->c] == IRA_U16;
            sljit_emit_op1(c, wide ? SLJIT_MOV_U16 : SLJIT_MOV_U8, SLJIT_R3, 0, SLJIT_MEM2(SLJIT_R1, SLJIT_R0), wide);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R3, 0);
            struct sljit_jump *done = sljit_emit_jump(c, SLJIT_JUMP);
            sljit_set_label(out, sljit_emit_label(c));
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), O(b));
            sljit_set_label(done, sljit_emit_label(c));
            break;
        }
        case IR_ASET:
            for (sljit_sw w = 0; w < (sljit_sw)sizeof(irarr); w += (sljit_sw)sizeof(sljit_sw)) {
                sljit_emit_op1(c, SLJIT_MOV, SLJIT_R0, 0, SLJIT_MEM1(SLJIT_S0), ARRAY(o->a) + w);
                sljit_emit_op1(c, SLJIT_MOV, SLJIT_MEM1(SLJIT_S0), ARRAY(o->c) + w, SLJIT_R0, 0);
            }
            break;
        case IR_LEN:
            array_len(&x, o->c);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, O(d), SLJIT_R2, 0);
            break;
        case IR_LOADJ: {
            /* d = the number in element a; at a place that is not an element the code exits, and so at another value
               of a plain array: the prototype chain, a getter, a string, or undefined for a ?? default need the
               interpreter */
            struct sljit_jump *frac, *out, *other = NULL;
            element(&x, o->c, a, &frac, &out);
            if (arr_type[o->c] != IRA_JSV) {
                load_typed(&x, arr_type[o->c], d);
            } else {
                sljit_emit_op2_shift(c, SLJIT_ADD | SLJIT_SHL_IMM, SLJIT_R1, 0, SLJIT_R1, 0, SLJIT_R0, 0, IR_JSV_SHIFT);
                sljit_emit_op1(c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_MEM1(SLJIT_R1), IR_JSV_TAG);
                struct sljit_jump *is_float = sljit_emit_cmp(c, SLJIT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_FLOAT64);
                other = sljit_emit_cmp(c, SLJIT_NOT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_INT);
                sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R0, 0, SLJIT_MEM1(SLJIT_R1), 0);
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R0, 0);
                struct sljit_jump *loaded = sljit_emit_jump(c, SLJIT_JUMP);
                sljit_set_label(is_float, sljit_emit_label(c));
                sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_MEM1(SLJIT_R1), 0);
                sljit_set_label(loaded, sljit_emit_label(c));
            }
            /* the exit, out of the way of the read */
            struct sljit_jump *done = sljit_emit_jump(c, SLJIT_JUMP);
            struct sljit_label *leave = sljit_emit_label(c);
            sljit_set_label(frac, leave);
            sljit_set_label(out, leave);
            if (other)
                sljit_set_label(other, leave);
            take_exit(&x, o, exits);
            sljit_set_label(done, sljit_emit_label(c));
            break;
        }
        case IR_STOREJ: {
            /* element a = regs[b], where a number is (no reference to drop): an int32 when the number is one (not -0),
               as QuickJS keeps it, else a float64; elsewhere the code exits before the write */
            struct sljit_jump *frac, *out;
            element(&x, o->c, a, &frac, &out);
            sljit_emit_op2_shift(c, SLJIT_ADD | SLJIT_SHL_IMM, SLJIT_R1, 0, SLJIT_R1, 0, SLJIT_R0, 0, IR_JSV_SHIFT);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_MEM1(SLJIT_R1), IR_JSV_TAG);
            struct sljit_jump *number = sljit_emit_cmp(c, SLJIT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_FLOAT64);
            struct sljit_jump *other = sljit_emit_cmp(c, SLJIT_NOT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_INT);
            sljit_set_label(number, sljit_emit_label(c));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(b));
            sljit_emit_fop1(c, SLJIT_CONV_S32_FROM_F64, SLJIT_R0, 0, SLJIT_FR0, 0);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, SLJIT_FR1, 0, SLJIT_R0, 0);
            struct sljit_jump *inexact = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_NOT_EQUAL, SLJIT_FR0, 0, SLJIT_FR1, 0);
            sljit_emit_fcopy(c, SLJIT_COPY_FROM_F64, SLJIT_FR0, SLJIT_R2);
            struct sljit_jump *zero = sljit_emit_cmp(c, SLJIT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, 0);
            struct sljit_jump *nonzero = sljit_emit_cmp(c, SLJIT_NOT_EQUAL, SLJIT_R0, 0, SLJIT_IMM, 0);
            /* -0 */
            struct sljit_label *as_float = sljit_emit_label(c);
            sljit_set_label(inexact, as_float);
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_MEM1(SLJIT_R1), 0, SLJIT_FR0, 0);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_MEM1(SLJIT_R1), IR_JSV_TAG, SLJIT_IMM, IR_TAG_FLOAT64);
            struct sljit_jump *stored = sljit_emit_jump(c, SLJIT_JUMP);
            struct sljit_label *as_int = sljit_emit_label(c);
            sljit_set_label(zero, as_int);
            sljit_set_label(nonzero, as_int);
            sljit_emit_op1(c, SLJIT_MOV_U32, SLJIT_R0, 0, SLJIT_R0, 0);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_MEM1(SLJIT_R1), 0, SLJIT_R0, 0);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_MEM1(SLJIT_R1), IR_JSV_TAG, SLJIT_IMM, IR_TAG_INT);
            struct sljit_jump *done = sljit_emit_jump(c, SLJIT_JUMP);
            struct sljit_label *leave = sljit_emit_label(c);
            sljit_set_label(frac, leave);
            sljit_set_label(out, leave);
            sljit_set_label(other, leave);
            take_exit(&x, o, exits);
            struct sljit_label *end = sljit_emit_label(c);
            sljit_set_label(stored, end);
            sljit_set_label(done, end);
            break;
        }
        case IR_STOREI: {
            /* arrays[c][a] = regs[b]: an integer array stores the low bits of ToInt32, a Uint8ClampedArray clamps */
            int ty = arr_type[o->c];
            if (ty == IRA_U8C) {
                to_uint8_clamp(&x, b);
            } else if (ty != IRA_F32 && ty != IRA_F64) {
                to_int32(&x, b);
                sljit_emit_op1(c, SLJIT_MOV, SLJIT_R3, 0, SLJIT_R0, 0);
            }
            struct sljit_jump *frac, *out;
            element(&x, o->c, a, &frac, &out);
            sljit_s32 at = SLJIT_MEM2(SLJIT_R1, SLJIT_R0);
            sljit_sw shift = elem_shift[ty];
            if (ty == IRA_F32) {
                sljit_emit_fop1(c, SLJIT_CONV_F32_FROM_F64, SLJIT_FR0, 0, O(b));
                sljit_emit_fop1(c, SLJIT_MOV_F32, at, shift, SLJIT_FR0, 0);
            } else if (ty == IRA_F64) {
                sljit_emit_fop1(c, SLJIT_MOV_F64, at, shift, O(b));
            } else {
                sljit_s32 store = shift == 0 ? SLJIT_MOV_U8 : shift == 1 ? SLJIT_MOV_U16 : SLJIT_MOV32;
                sljit_emit_op1(c, store, at, shift, SLJIT_R3, 0);
            }
            struct sljit_label *skip = sljit_emit_label(c);
            sljit_set_label(out, skip);
            sljit_set_label(frac, skip);
            break;
        }
        case IR_LOADA:
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_R0, 0, SLJIT_S0, 0);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_R1, 0, SLJIT_IMM, o->c);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_IMM, o->b);
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS4(W, P, W, W, F64), SLJIT_IMM, (sljit_sw)o->fn);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, O(d), SLJIT_RETURN_REG, 0);
            break;
        case IR_FILL:
            sljit_emit_op2(c, SLJIT_ADD, SLJIT_R0, 0, SLJIT_S0, 0, SLJIT_IMM, ARRAY(o->c));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS2V(P, F64), SLJIT_IMM, (sljit_sw)o->fn);
            break;
        case IR_JMP:
            jumps[k] = sljit_emit_jump(c, SLJIT_JUMP);
            break;
        case IR_JNOT: {
            static const sljit_s32 inverse[] = {
                SLJIT_UNORDERED_OR_GREATER_EQUAL, /* !(a < b) */
                SLJIT_UNORDERED_OR_GREATER,       /* !(a <= b) */
                SLJIT_UNORDERED_OR_LESS_EQUAL,    /* !(a > b) */
                SLJIT_UNORDERED_OR_LESS,          /* !(a >= b) */
                SLJIT_UNORDERED_OR_NOT_EQUAL,     /* !(a == b) */
                SLJIT_ORDERED_EQUAL,              /* !(a != b) */
            };
            jumps[k] = sljit_emit_fcmp(c, inverse[o->c], O(a), O(b));
            break;
        }
        case IR_JFALSE:
            /* 0, -0, and NaN are false */
            sljit_emit_fset64(c, SLJIT_FR1, 0.0);
            jumps[k] = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_EQUAL, O(a), SLJIT_FR1, 0);
            break;
        case IR_RET:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, ret), O(a));
            sljit_emit_return(c, SLJIT_MOV32, SLJIT_IMM, IR_OK);
            break;
        }
    }
    for (size_t k = 0; k < n; k++)
        if (jumps[k])
            sljit_set_label(jumps[k], labels[ops[k].t]);
    /* SLJIT errors stick: a failed allocation while emitting, or no executable memory */
    void *made = sljit_get_compiler_error(c) == SLJIT_SUCCESS ? sljit_generate_code(c, 0, NULL) : NULL;
    if (made) {
        *fn = (irfn)made;
        *size = sljit_get_generated_code_size(c);
        status = IR_OK;
    } else if (sljit_get_compiler_error(c) != SLJIT_ERR_EX_ALLOC_FAILED) {
        abort();
    }
    sljit_free_compiler(c);
    free(lw);
    free(labels);
    free(jumps);
    free(target);
    free(x.loc);
    return status;
}

void kj_free_code(irfn code)
{
    sljit_free_code((void *)code, NULL);
}

void kj_free_unused(void)
{
    sljit_free_unused_memory_exec();
}
