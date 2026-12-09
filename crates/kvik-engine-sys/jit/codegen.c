/* The code generator of the JIT on SLJIT (KVIK-61): VM registers get CPU float registers by a linear scan over live
   ranges (saved registers for ranges that cross a call), and min, max, ToInt32, and the bit ops run inline with the
   exact JS semantics. IR_CALL1, IR_CALL2,
   and IR_FILL call C helpers. Each loop head polls for interrupts as the interpreter does at a backward jump.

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

_Static_assert(SLJIT_NUMBER_OF_FLOAT_REGISTERS <= IR_SAVE_SLOTS, "the save area holds every scratch float register");

#define ARRAY(slot) ((sljit_sw)offsetof(irenv, arrays) + (sljit_sw)(slot) * (sljit_sw)sizeof(irarr))

typedef struct {
    struct sljit_compiler *c;
    sljit_s32 *loc;            /* CPU float register of each VM register, or 0: memory */
    struct sljit_jump **stops; /* the jumps to the exit with IR_STOP */
    int nstops;
    struct sljit_jump **slows; /* the fast calls of the slow path of ToInt32 */
    int nslows;
    struct sljit_jump **bails; /* the jumps to the exit with IR_BAIL */
    int nbails;
    int oom;
} ctx;

/* Append j to the list of n jumps; a failed allocation marks the compile as failed. */
static void push_jump(ctx *x, struct sljit_jump ***list, int *n, struct sljit_jump *j)
{
    struct sljit_jump **grown = realloc(*list, (*n + 1) * sizeof **list);
    if (!grown) {
        x->oom = 1;
        return;
    }
    *list = grown;
    grown[(*n)++] = j;
}

static opnd V(ctx *x, uint16_t v)
{
    if (v == IR_NONE)
        return (opnd){0, 0};
    if (x->loc[v])
        return (opnd){x->loc[v], 0};
    return (opnd){SLJIT_MEM1(SLJIT_S1), (sljit_sw)v * 8};
}

#define O(o) (o).r, (o).w

static int is_call(uint32_t k)
{
    return k == IR_CALL1 || k == IR_CALL2 || k == IR_FILL;
}

static int is_jump(uint32_t k)
{
    return k == IR_JMP || k == IR_JFALSE || k == IR_JNOT;
}

/* The weight of a use at each op: 10 per enclosing loop, up to 10^4. A loop is [t, k] for a backward jump at k. */
static int *loop_weights(const irop *ops, size_t n)
{
    int *w = malloc((n + 1) * sizeof(int));
    if (!w)
        return NULL;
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
    case IR_MOV: case IR_NEG: case IR_ABS: case IR_CALL1:
        out[0] = o->d; out[1] = o->a; return 2;
    case IR_ADD: case IR_SUB: case IR_MUL: case IR_DIV: case IR_CALL2:
    case IR_MIN: case IR_MAX: case IR_AND: case IR_OR: case IR_SHL:
    case IR_XOR: case IR_SAR: case IR_SHR: case IR_IMUL:
        out[0] = o->d; out[1] = o->a; out[2] = o->b; return 3;
    case IR_LOADI: out[0] = o->d; out[1] = o->a; out[2] = o->b; return 3;
    case IR_LOADJ: out[0] = o->d; out[1] = o->a; out[2] = o->b; return o->b == IR_NONE ? 2 : 3;
    case IR_LEN: out[0] = o->d; return 1;
    case IR_STOREI: out[0] = o->a; out[1] = o->b; return 2;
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

/* Linear scan: assign CPU float registers to VM registers. Returns -1 when an allocation failed. */
static int allocate(const irop *ops, size_t n, const int *lw, int nregs, const uint8_t *livein, sljit_s32 *loc,
                     int *nscratch, int *nsaved)
{
    int *first = malloc(nregs * sizeof(int) + 1), *last = malloc(nregs * sizeof(int) + 1);
    int *weight = calloc(nregs + 1, sizeof(int));
    range *rs = malloc(nregs * sizeof(range) + 1);
    range **holder = calloc(SLJIT_NUMBER_OF_FLOAT_REGISTERS + 2, sizeof(range *));
    if (!first || !last || !weight || !rs || !holder) {
        free(first);
        free(last);
        free(weight);
        free(rs);
        free(holder);
        return -1;
    }
    for (int v = 0; v < nregs; v++) {
        first[v] = livein[v] ? 0 : INT32_MAX;
        last[v] = -1;
    }
    for (size_t k = 0; k < n; k++) {
        uint16_t u[3];
        int m = uses(&ops[k], u);
        for (int i = 0; i < m; i++) {
            if ((int)k < first[u[i]]) first[u[i]] = (int)k;
            if ((int)k > last[u[i]]) last[u[i]] = (int)k;
            weight[u[i]] += lw[k];
        }
    }
    /* A value that lives into a loop lives through the whole loop. */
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
                if (inside && first[v] < ls && last[v] < le) {
                    last[v] = le;
                    changed = 1;
                }
            }
        }
    }
    int nr = 0;
    for (int v = 0; v < nregs; v++) {
        if (last[v] < 0)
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
        for (int s = 0; s < SLJIT_NUMBER_OF_FLOAT_REGISTERS + 2; s++)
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
    return 0;
}

/* ToInt32 of `src` into R0, sign-extended, with R1 and FR0 as temporaries. The 64-bit truncation is exact below 2^63;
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
    push_jump(x, &x->slows, &x->nslows, sljit_emit_jump(c, SLJIT_FAST_CALL));
    sljit_set_label(fits, sljit_emit_label(c));
    sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R0, 0, SLJIT_R0, 0);
}

/* The slow path of ToInt32, once per function: NaN gives 0, and |x| >= 2^63 gives (mantissa << exponent) mod 2^32
   from the bits of FR0, into R0. Uses R1 and R2. */
static void to_int32_slow(ctx *x)
{
    struct sljit_compiler *c = x->c;
    struct sljit_label *entry = sljit_emit_label(c);
    for (int i = 0; i < x->nslows; i++)
        sljit_set_label(x->slows[i], entry);
    sljit_emit_op_dst(c, SLJIT_FAST_ENTER, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, link));
    sljit_emit_op1(c, SLJIT_MOV, SLJIT_R0, 0, SLJIT_IMM, 0);
    struct sljit_jump *nan = sljit_emit_fcmp(c, SLJIT_UNORDERED, SLJIT_FR0, 0, SLJIT_FR0, 0);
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
    sljit_set_label(positive, sljit_emit_label(c));
    sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R0, 0, SLJIT_R0, 0);
    struct sljit_label *done = sljit_emit_label(c);
    sljit_set_label(nan, done);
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

/* The pointer and the length of an array into R1 and R2. */
static void array(ctx *x, uint16_t slot)
{
    sljit_emit_op1(x->c, SLJIT_MOV_P, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_S0), ARRAY(slot));
    sljit_emit_op1(x->c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_MEM1(SLJIT_S0), ARRAY(slot) + (sljit_sw)sizeof(float *));
}

/* The interrupt poll at a loop head: decrement the counter, and when it reaches 0, call the poll; the scratch float
   registers wait in the save area after the VM registers (a VM register's own slot may be a constant that the next
   call reads). A non-zero result stops the code. */
static void poll(ctx *x, int nregs, int fscratch)
{
    struct sljit_compiler *c = x->c;
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R0, 0, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, counter));
    sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_R0), 0);
    sljit_emit_op2(c, SLJIT_SUB32, SLJIT_R1, 0, SLJIT_R1, 0, SLJIT_IMM, 1);
    sljit_emit_op1(c, SLJIT_MOV32, SLJIT_MEM1(SLJIT_R0), 0, SLJIT_R1, 0);
    struct sljit_jump *go = sljit_emit_cmp(c, SLJIT_SIG_GREATER | SLJIT_32, SLJIT_R1, 0, SLJIT_IMM, 0);
    for (int r = 2; r < fscratch; r++)
        sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_MEM1(SLJIT_S1), (sljit_sw)(nregs + r) * 8, SLJIT_FR(r), 0);
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R0, 0, SLJIT_S0, 0);
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, poll));
    sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS1(W, P), SLJIT_R1, 0);
    push_jump(x, &x->stops, &x->nstops, sljit_emit_cmp(c, SLJIT_NOT_EQUAL | SLJIT_32, SLJIT_R0, 0, SLJIT_IMM, 0));
    for (int r = 2; r < fscratch; r++)
        sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR(r), 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)(nregs + r) * 8);
    sljit_set_label(go, sljit_emit_label(c));
}

int kj_codegen(const irop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type, irfn *fn,
               size_t *size)
{
    ctx x;
    memset(&x, 0, sizeof x);
    int fscratch = 0, fsaved = 0, status = IR_NO_MEMORY;
    struct sljit_compiler *c = x.c = sljit_create_compiler(NULL);
    int *lw = loop_weights(ops, n);
    x.loc = calloc(nregs + 1, sizeof(sljit_s32));
    struct sljit_label **labels = calloc(n + 1, sizeof *labels);
    struct sljit_jump **jumps = calloc(n + 1, sizeof *jumps);
    char *target = calloc(n + 1, 1); /* 1: a jump target, 2: a loop head */
    if (!c || !lw || !x.loc || !labels || !jumps || !target ||
        allocate(ops, n, lw, nregs, livein, x.loc, &fscratch, &fsaved))
        goto out;
    for (size_t k = 0; k < n; k++)
        if (is_jump(ops[k].kind))
            target[ops[k].t] |= ops[k].t <= k ? 2 : 1;

    sljit_emit_enter(c, 0, SLJIT_ARGS1(32, P), 4 | SLJIT_ENTER_FLOAT(fscratch), 2 | SLJIT_ENTER_FLOAT(fsaved), 0);
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_S1, 0, SLJIT_MEM1(SLJIT_S0), offsetof(irenv, regs));
    for (int v = 0; v < nregs; v++)
        if (livein[v] && x.loc[v])
            sljit_emit_fop1(c, SLJIT_MOV_F64, x.loc[v], 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)v * 8);

    for (size_t k = 0; k < n; k++) {
        const irop *o = &ops[k];
        if (target[k])
            labels[k] = sljit_emit_label(c);
        if (target[k] & 2)
            poll(&x, nregs, fscratch);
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
            /* d = arrays[c][a], or regs[b] when a is not an index in range */
            array(&x, o->c);
            sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, O(a));
            /* Only an integral index reads an element: NaN, 1.5, and +-Infinity read undefined. */
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, SLJIT_FR1, 0, SLJIT_R0, 0);
            struct sljit_jump *frac = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_NOT_EQUAL, SLJIT_FR1, 0, O(a));
            struct sljit_jump *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, SLJIT_R2, 0);
            sljit_s32 at = SLJIT_MEM2(SLJIT_R1, SLJIT_R0);
            sljit_sw shift = elem_shift[arr_type[o->c]];
            switch (arr_type[o->c]) {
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
                sljit_emit_op1(c, load[arr_type[o->c]], SLJIT_R3, 0, at, shift);
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R3, 0);
                break;
            }
            }
            struct sljit_jump *done = sljit_emit_jump(c, SLJIT_JUMP);
            struct sljit_label *dflt = sljit_emit_label(c);
            sljit_set_label(out, dflt);
            sljit_set_label(frac, dflt);
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), O(b));
            sljit_set_label(done, sljit_emit_label(c));
            break;
        }
        case IR_LEN:
            array(&x, o->c);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, O(d), SLJIT_R2, 0);
            break;
        case IR_LOADJ: {
            /* d = the number in element a of a plain array; a fraction, an index out of range, or another value bails:
               the prototype chain, a getter, or a string would need the interpreter */
            array(&x, o->c);
            sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, O(a));
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, SLJIT_FR1, 0, SLJIT_R0, 0);
            push_jump(&x, &x.bails, &x.nbails, sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_NOT_EQUAL, SLJIT_FR1, 0, O(a)));
            push_jump(&x, &x.bails, &x.nbails, sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, SLJIT_R2, 0));
            sljit_emit_op2(c, SLJIT_SHL, SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_IMM, IR_JSV_SHIFT);
            sljit_emit_op2(c, SLJIT_ADD, SLJIT_R1, 0, SLJIT_R1, 0, SLJIT_R0, 0);
            sljit_emit_op1(c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_MEM1(SLJIT_R1), IR_JSV_TAG);
            struct sljit_jump *is_int = sljit_emit_cmp(c, SLJIT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_INT);
            struct sljit_jump *is_float = sljit_emit_cmp(c, SLJIT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_FLOAT64);
            struct sljit_jump *is_undef = NULL, *is_null = NULL;
            if (o->b != IR_NONE) {
                is_undef = sljit_emit_cmp(c, SLJIT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_UNDEFINED);
                is_null = sljit_emit_cmp(c, SLJIT_EQUAL, SLJIT_R2, 0, SLJIT_IMM, IR_TAG_NULL);
            }
            push_jump(&x, &x.bails, &x.nbails, sljit_emit_jump(c, SLJIT_JUMP));
            sljit_set_label(is_int, sljit_emit_label(c));
            sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R0, 0, SLJIT_MEM1(SLJIT_R1), 0);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R0, 0);
            struct sljit_jump *done1 = sljit_emit_jump(c, SLJIT_JUMP);
            sljit_set_label(is_float, sljit_emit_label(c));
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_MEM1(SLJIT_R1), 0);
            struct sljit_jump *done2 = NULL;
            if (o->b != IR_NONE) {
                done2 = sljit_emit_jump(c, SLJIT_JUMP);
                struct sljit_label *dflt = sljit_emit_label(c);
                sljit_set_label(is_undef, dflt);
                sljit_set_label(is_null, dflt);
                sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), O(b));
            }
            struct sljit_label *done = sljit_emit_label(c);
            sljit_set_label(done1, done);
            if (done2)
                sljit_set_label(done2, done);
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
            array(&x, o->c);
            sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, O(a));
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, SLJIT_FR1, 0, SLJIT_R0, 0);
            struct sljit_jump *frac = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_NOT_EQUAL, SLJIT_FR1, 0, O(a));
            struct sljit_jump *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, SLJIT_R2, 0);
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
    if (x.nstops) {
        struct sljit_label *stop = sljit_emit_label(c);
        for (int i = 0; i < x.nstops; i++)
            sljit_set_label(x.stops[i], stop);
        sljit_emit_return(c, SLJIT_MOV32, SLJIT_IMM, IR_STOP);
    }
    if (x.nbails) {
        struct sljit_label *bail = sljit_emit_label(c);
        for (int i = 0; i < x.nbails; i++)
            sljit_set_label(x.bails[i], bail);
        sljit_emit_return(c, SLJIT_MOV32, SLJIT_IMM, IR_BAIL);
    }
    if (x.nslows)
        to_int32_slow(&x);

    /* SLJIT errors stick: one check at the end sees a failed allocation of the compiler too */
    if (!x.oom && sljit_get_compiler_error(c) == SLJIT_SUCCESS) {
        void *made = sljit_generate_code(c, 0, NULL);
        if (made) {
            *fn = (irfn)made;
            *size = sljit_get_generated_code_size(c);
            status = IR_OK;
        } else if (sljit_get_compiler_error(c) == SLJIT_ERR_EX_ALLOC_FAILED) {
            status = IR_NO_EXEC;
        }
    }
out:
    if (c)
        sljit_free_compiler(c);
    free(lw);
    free(x.stops);
    free(x.slows);
    free(x.bails);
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
