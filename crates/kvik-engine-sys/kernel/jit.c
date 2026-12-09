/* The kernel JIT on SLJIT (KVIK-61): VM registers get CPU float registers by a linear scan over live
   ranges (saved registers for ranges that cross a call), the most used arrays keep their pointer and length in saved
   integer registers, and min, max, ToInt32, &, |, << run inline with the exact JS semantics. Ops that stay calls:
   sin, exp, floor, round, atan2, hypot, pow, fill. */

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "sljitLir.h"

#include "kop.h"

typedef struct {
    sljit_s32 r;
    sljit_sw w;
} opnd;

#define MAX_ARRAYS 64
/* Hot arrays take S2.. in pairs: 4 on arm64, 2 on x86-64 System V, which has 6 saved registers. */
#define HOT_FIT ((SLJIT_NUMBER_OF_SAVED_REGISTERS - 2) / 2)
#define HOT_ARRAYS (HOT_FIT < 4 ? HOT_FIT : 4)
_Static_assert(4 + 2 + 2 * HOT_ARRAYS <= SLJIT_NUMBER_OF_REGISTERS, "R0-R3, S0, S1 and the hot arrays fit");

typedef struct {
    struct sljit_compiler *c;
    sljit_s32 *loc;               /* CPU float register of each VM register, or 0: memory */
    sljit_s32 arr_ptr[MAX_ARRAYS]; /* saved int register of a hot array's pointer, or 0 */
    sljit_s32 arr_len[MAX_ARRAYS];
} ctx;

static opnd V(ctx *x, uint16_t v)
{
    if (x->loc[v])
        return (opnd){x->loc[v], 0};
    return (opnd){SLJIT_MEM1(SLJIT_S0), (sljit_sw)v * 8};
}

#define O(o) (o).r, (o).w

static int is_call(uint32_t k)
{
    return k == K_CALL1 || k == K_CALL2 || k == K_FILL;
}

static int is_jump(uint32_t k)
{
    return k == K_JMP || k == K_JNOTLT || k == K_JFALSE || k == K_INCLT || k == K_JNOT;
}

/* The VM registers that an op reads and writes. */
static int uses(const kop *o, uint16_t *out)
{
    switch (o->kind) {
    case K_MOV: case K_NEG: case K_ABS: case K_CALL1: case K_INT32:
        out[0] = o->d; out[1] = o->a; return 2;
    case K_ADD: case K_SUB: case K_MUL: case K_DIV: case K_CALL2:
    case K_MIN: case K_MAX: case K_AND: case K_OR: case K_SHL:
    case K_XOR: case K_SAR: case K_SHR: case K_IMUL:
        out[0] = o->d; out[1] = o->a; out[2] = o->b; return 3;
    case K_LOADI: out[0] = o->d; out[1] = o->a; out[2] = o->b; return 3;
    case K_STOREI: out[0] = o->a; out[1] = o->b; return 2;
    case K_FILL: out[0] = o->a; return 1;
    case K_JNOTLT: case K_INCLT: case K_JNOT: out[0] = o->a; out[1] = o->b; return 2;
    case K_JFALSE: case K_RET: out[0] = o->a; return 1;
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

/* Linear scan: assign CPU float registers to VM registers. */
static void allocate(const kop *ops, size_t n, int nregs, const uint8_t *livein, sljit_s32 *loc,
                     int *nscratch, int *nsaved)
{
    int *depth = calloc(n + 1, sizeof(int));
    int *first = malloc(nregs * sizeof(int)), *last = malloc(nregs * sizeof(int)), *weight = calloc(nregs, sizeof(int));
    for (int v = 0; v < nregs; v++) {
        first[v] = livein[v] ? 0 : INT32_MAX;
        last[v] = -1;
    }
    /* Loops: [t, k] for each backward jump. */
    for (size_t k = 0; k < n; k++)
        if (is_jump(ops[k].kind) && ops[k].t <= k)
            for (size_t i = ops[k].t; i <= k; i++)
                depth[i]++;
    for (size_t k = 0; k < n; k++) {
        uint16_t u[3];
        int m = uses(&ops[k], u);
        int w = 1;
        for (int d = 0; d < depth[k] && d < 4; d++)
            w *= 10;
        for (int i = 0; i < m; i++) {
            if ((int)k < first[u[i]]) first[u[i]] = (int)k;
            if ((int)k > last[u[i]]) last[u[i]] = (int)k;
            weight[u[i]] += w;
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
    range *rs = malloc(nregs * sizeof(range));
    int nr = 0;
    for (int v = 0; v < nregs; v++) {
        if (last[v] < 0)
            continue;
        /* A call clobbers the scratch registers: v survives each call from its first op (a live-in v starts before
           op 0) to before its last use, except the call that writes v. */
        int crosses = 0;
        for (int k = first[v]; k < last[v]; k++)
            if (is_call(ops[k].kind) && (ops[k].kind == K_FILL || ops[k].d != v)) {
                crosses = 1;
                break;
            }
        rs[nr++] = (range){first[v], last[v], weight[v], crosses, (uint16_t)v};
    }
    qsort(rs, nr, sizeof(range), by_start);

    /* Pools: saved float registers FS0.., scratch FR2.. (FR0 and FR1 stay temporaries). */
    int saved_max = SLJIT_NUMBER_OF_SAVED_FLOAT_REGISTERS;
    int scratch_max = SLJIT_NUMBER_OF_FLOAT_REGISTERS - saved_max - 2;
    range **holder = calloc(SLJIT_NUMBER_OF_FLOAT_REGISTERS + 2, sizeof(range *));
    int used_saved = 0, used_scratch = 0;
    for (int i = 0; i < nr; i++) {
        range *r = &rs[i];
        /* Free the registers whose range ended. */
        for (int s = 0; s < SLJIT_NUMBER_OF_FLOAT_REGISTERS + 2; s++)
            if (holder[s] && holder[s]->end < r->start)
                holder[s] = NULL;
        int pick = -1;
        for (int s = 0; s < saved_max && pick < 0; s++)
            if (!holder[s] && (r->crosses || 1))
                pick = s;
        if (!r->crosses) {
            /* Prefer a scratch register for a range with no call, and keep saved ones for those that need them. */
            for (int s = 0; s < scratch_max; s++)
                if (!holder[saved_max + s]) {
                    pick = saved_max + s;
                    break;
                }
            if (pick < 0)
                for (int s = 0; s < saved_max; s++)
                    if (!holder[s]) {
                        pick = s;
                        break;
                    }
        }
        if (pick < 0) {
            /* Evict the lightest holder this range may use, if it is lighter. */
            int lo = r->crosses ? saved_max : saved_max + scratch_max;
            int victim = -1;
            for (int s = 0; s < lo; s++)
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
    free(depth);
    free(first);
    free(last);
    free(weight);
}

/* ToInt32 of `src` into the int register `rd`, with R1 and R2 as temporaries. */
static void to_int32(ctx *x, opnd src, sljit_s32 rd)
{
    struct sljit_compiler *c = x->c;
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(src));
    sljit_emit_fset64(c, SLJIT_FR1, -2147483648.0);
    struct sljit_jump *slow1 = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_LESS, SLJIT_FR0, 0, SLJIT_FR1, 0);
    sljit_emit_fset64(c, SLJIT_FR1, 2147483648.0);
    struct sljit_jump *slow2 = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_GREATER_EQUAL, SLJIT_FR0, 0, SLJIT_FR1, 0);
    sljit_emit_fop1(c, SLJIT_CONV_S32_FROM_F64, rd, 0, SLJIT_FR0, 0);
    struct sljit_jump *done1 = sljit_emit_jump(c, SLJIT_JUMP);

    struct sljit_label *slow = sljit_emit_label(c);
    sljit_set_label(slow1, slow);
    sljit_set_label(slow2, slow);
    /* NaN gives 0. */
    sljit_emit_op1(c, SLJIT_MOV, rd, 0, SLJIT_IMM, 0);
    struct sljit_jump *done2 = sljit_emit_fcmp(c, SLJIT_UNORDERED, SLJIT_FR0, 0, SLJIT_FR0, 0);
    sljit_emit_fop1(c, SLJIT_ABS_F64, SLJIT_FR1, 0, SLJIT_FR0, 0);
    sljit_emit_fset64(c, SLJIT_FR0, 9223372036854775808.0);
    struct sljit_jump *huge = sljit_emit_fcmp(c, SLJIT_F_GREATER_EQUAL, SLJIT_FR1, 0, SLJIT_FR0, 0);
    /* 2^31 <= |x| < 2^63: the low 32 bits of the 64-bit truncation. */
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(src));
    sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, rd, 0, SLJIT_FR0, 0);
    sljit_emit_op1(c, SLJIT_MOV_S32, rd, 0, rd, 0);
    struct sljit_jump *done3 = sljit_emit_jump(c, SLJIT_JUMP);

    /* |x| >= 2^63 (Infinity included): from the bits, (mantissa << exponent) mod 2^32, or 0. */
    sljit_set_label(huge, sljit_emit_label(c));
    sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(src));
    sljit_emit_fcopy(c, SLJIT_COPY_FROM_F64, SLJIT_FR0, SLJIT_R1);
    sljit_emit_op2(c, SLJIT_LSHR, SLJIT_R2, 0, SLJIT_R1, 0, SLJIT_IMM, 52);
    sljit_emit_op2(c, SLJIT_AND, SLJIT_R2, 0, SLJIT_R2, 0, SLJIT_IMM, 0x7ff);
    sljit_emit_op2(c, SLJIT_SUB, SLJIT_R2, 0, SLJIT_R2, 0, SLJIT_IMM, 1075);
    sljit_emit_op1(c, SLJIT_MOV, rd, 0, SLJIT_IMM, 0);
    struct sljit_jump *zero = sljit_emit_cmp(c, SLJIT_SIG_GREATER_EQUAL, SLJIT_R2, 0, SLJIT_IMM, 32);
    sljit_emit_op2(c, SLJIT_AND, rd, 0, SLJIT_R1, 0, SLJIT_IMM, (sljit_sw)0xfffffffffffffLL);
    sljit_emit_op2(c, SLJIT_OR, rd, 0, rd, 0, SLJIT_IMM, (sljit_sw)0x10000000000000LL);
    sljit_emit_op2(c, SLJIT_SHL, rd, 0, rd, 0, SLJIT_R2, 0);
    struct sljit_jump *positive = sljit_emit_cmp(c, SLJIT_SIG_GREATER_EQUAL, SLJIT_R1, 0, SLJIT_IMM, 0);
    sljit_emit_op2(c, SLJIT_SUB, rd, 0, SLJIT_IMM, 0, rd, 0);
    sljit_set_label(positive, sljit_emit_label(c));
    sljit_emit_op1(c, SLJIT_MOV_S32, rd, 0, rd, 0);
    struct sljit_label *done = sljit_emit_label(c);
    sljit_set_label(zero, done);
    sljit_set_label(done1, done);
    sljit_set_label(done2, done);
    sljit_set_label(done3, done);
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

/* The pointer and the length of an array: saved registers when hot, else R1 and R2. */
static void array(ctx *x, uint16_t slot, sljit_s32 *ptr, sljit_s32 *len)
{
    if (x->arr_ptr[slot]) {
        *ptr = x->arr_ptr[slot];
        *len = x->arr_len[slot];
        return;
    }
    sljit_emit_op1(x->c, SLJIT_MOV_P, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)slot * sizeof(karr));
    sljit_emit_op1(x->c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)slot * sizeof(karr) + sizeof(float *));
    *ptr = SLJIT_R1;
    *len = SLJIT_R2;
}

kfn kjit_compile(const kop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type, void **code)
{
    ctx x;
    memset(&x, 0, sizeof x);
    x.loc = calloc(nregs, sizeof(sljit_s32));
    int fscratch, fsaved;
    allocate(ops, n, nregs, livein, x.loc, &fscratch, &fsaved);

    /* Hot arrays: by weighted use. */
    int arr_weight[MAX_ARRAYS] = {0};
    {
        int *depth = calloc(n + 1, sizeof(int));
        for (size_t k = 0; k < n; k++)
            if (is_jump(ops[k].kind) && ops[k].t <= k)
                for (size_t i = ops[k].t; i <= k; i++)
                    depth[i]++;
        for (size_t k = 0; k < n; k++)
            if (ops[k].kind == K_LOADI || ops[k].kind == K_STOREI) {
                int w = 1;
                for (int d = 0; d < depth[k] && d < 4; d++)
                    w *= 10;
                arr_weight[ops[k].c] += w;
            }
        free(depth);
    }
    int hot = 0;
    for (; hot < HOT_ARRAYS; hot++) {
        int best = -1;
        for (int s = 0; s < MAX_ARRAYS; s++)
            if (arr_weight[s] > 0 && !x.arr_ptr[s] && (best < 0 || arr_weight[s] > arr_weight[best]))
                best = s;
        if (best < 0)
            break;
        x.arr_ptr[best] = SLJIT_S(2 + 2 * hot);
        x.arr_len[best] = SLJIT_S(3 + 2 * hot);
    }

    struct sljit_compiler *c = sljit_create_compiler(NULL);
    x.c = c;
    struct sljit_label **labels = calloc(n + 1, sizeof *labels);
    struct sljit_jump **jumps = calloc(n, sizeof *jumps);
    char *target = calloc(n + 1, 1);
    for (size_t k = 0; k < n; k++)
        if (is_jump(ops[k].kind))
            target[ops[k].t] = 1;

    sljit_emit_enter(c, 0, SLJIT_ARGS2(F64, P, P), 4 | SLJIT_ENTER_FLOAT(fscratch),
                     (2 + 2 * hot) | SLJIT_ENTER_FLOAT(fsaved), 0);
    for (int s = 0; s < MAX_ARRAYS; s++)
        if (x.arr_ptr[s]) {
            sljit_emit_op1(c, SLJIT_MOV_P, x.arr_ptr[s], 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)s * sizeof(karr));
            sljit_emit_op1(c, SLJIT_MOV, x.arr_len[s], 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)s * sizeof(karr) + sizeof(float *));
        }
    for (int v = 0; v < nregs; v++)
        if (livein[v] && x.loc[v])
            sljit_emit_fop1(c, SLJIT_MOV_F64, x.loc[v], 0, SLJIT_MEM1(SLJIT_S0), (sljit_sw)v * 8);

    for (size_t k = 0; k < n; k++) {
        const kop *o = &ops[k];
        if (target[k])
            labels[k] = sljit_emit_label(c);
        opnd d = V(&x, o->d), a = V(&x, o->a), b = V(&x, o->b);
        switch (o->kind) {
        case K_MOV:
            if (!(d.r == a.r && d.w == a.w))
                sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), O(a));
            break;
        case K_ADD: sljit_emit_fop2(c, SLJIT_ADD_F64, O(d), O(a), O(b)); break;
        case K_SUB: sljit_emit_fop2(c, SLJIT_SUB_F64, O(d), O(a), O(b)); break;
        case K_MUL: sljit_emit_fop2(c, SLJIT_MUL_F64, O(d), O(a), O(b)); break;
        case K_DIV: sljit_emit_fop2(c, SLJIT_DIV_F64, O(d), O(a), O(b)); break;
        case K_NEG: sljit_emit_fop1(c, SLJIT_NEG_F64, O(d), O(a)); break;
        case K_ABS: sljit_emit_fop1(c, SLJIT_ABS_F64, O(d), O(a)); break;
        case K_MIN: min_max(&x, d, a, b, 0); break;
        case K_MAX: min_max(&x, d, a, b, 1); break;
        case K_INT32:
            to_int32(&x, a, SLJIT_R0);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R0, 0);
            break;
        case K_AND: case K_OR: case K_XOR: case K_SHL: case K_SAR: case K_SHR: case K_IMUL:
            to_int32(&x, a, SLJIT_R3);
            to_int32(&x, b, SLJIT_R0);
            switch (o->kind) {
            case K_SHL: case K_SAR: case K_SHR:
                sljit_emit_op2(c, SLJIT_AND32, SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_IMM, 31);
                sljit_emit_op2(c, o->kind == K_SHL ? SLJIT_SHL32 : o->kind == K_SAR ? SLJIT_ASHR32 : SLJIT_LSHR32,
                               SLJIT_R0, 0, SLJIT_R3, 0, SLJIT_R0, 0);
                break;
            case K_IMUL:
                sljit_emit_op2(c, SLJIT_MUL32, SLJIT_R0, 0, SLJIT_R3, 0, SLJIT_R0, 0);
                break;
            default:
                sljit_emit_op2(c, o->kind == K_AND ? SLJIT_AND32 : o->kind == K_OR ? SLJIT_OR32 : SLJIT_XOR32,
                               SLJIT_R0, 0, SLJIT_R3, 0, SLJIT_R0, 0);
                break;
            }
            if (o->kind == K_SHR) {
                /* >>> gives an unsigned 32-bit value */
                sljit_emit_op1(c, SLJIT_MOV_U32, SLJIT_R0, 0, SLJIT_R0, 0);
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, O(d), SLJIT_R0, 0);
            } else {
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R0, 0);
            }
            break;
        case K_CALL1:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS1(F64, F64), SLJIT_IMM, (sljit_sw)o->fn);
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_RETURN_FREG, 0);
            break;
        case K_CALL2:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR1, 0, O(b));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS2(F64, F64, F64), SLJIT_IMM, (sljit_sw)o->fn);
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_RETURN_FREG, 0);
            break;
        case K_LOADI: {
            /* d = arrays[c][a] ?? regs[b], with the index proven an integer */
            sljit_s32 ptr, len;
            array(&x, o->c, &ptr, &len);
            sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, O(a));
            /* Only an integral index reads an element: NaN, 1.5, and +-Infinity read undefined. */
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, SLJIT_FR1, 0, SLJIT_R0, 0);
            struct sljit_jump *frac = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_NOT_EQUAL, SLJIT_FR1, 0, O(a));
            struct sljit_jump *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, len, 0);
            switch (arr_type[o->c]) {
            case KA_F32:
                sljit_emit_fop1(c, SLJIT_MOV_F32, SLJIT_FR0, 0, SLJIT_MEM2(ptr, SLJIT_R0), 2);
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_F32, O(d), SLJIT_FR0, 0);
                break;
            case KA_I32:
                sljit_emit_op1(c, SLJIT_MOV_S32, SLJIT_R3, 0, SLJIT_MEM2(ptr, SLJIT_R0), 2);
                sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_S32, O(d), SLJIT_R3, 0);
                break;
            default:
                sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), SLJIT_MEM2(ptr, SLJIT_R0), 3);
                break;
            }
            struct sljit_jump *done = sljit_emit_jump(c, SLJIT_JUMP);
            struct sljit_label *dflt = sljit_emit_label(c);
            sljit_set_label(out, dflt);
            sljit_set_label(frac, dflt);
            sljit_emit_fop1(c, SLJIT_MOV_F64, O(d), O(b));
            sljit_set_label(done, sljit_emit_label(c));
            break;
        }
        case K_STOREI: {
            /* arrays[c][a] = regs[b]: an Int32Array stores ToInt32 of the value */
            if (arr_type[o->c] == KA_I32)
                to_int32(&x, b, SLJIT_R3);
            sljit_s32 ptr, len;
            array(&x, o->c, &ptr, &len);
            sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, O(a));
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_SW, SLJIT_FR1, 0, SLJIT_R0, 0);
            struct sljit_jump *frac = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_NOT_EQUAL, SLJIT_FR1, 0, O(a));
            struct sljit_jump *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, len, 0);
            switch (arr_type[o->c]) {
            case KA_F32:
                sljit_emit_fop1(c, SLJIT_CONV_F32_FROM_F64, SLJIT_FR0, 0, O(b));
                sljit_emit_fop1(c, SLJIT_MOV_F32, SLJIT_MEM2(ptr, SLJIT_R0), 2, SLJIT_FR0, 0);
                break;
            case KA_I32:
                sljit_emit_op1(c, SLJIT_MOV32, SLJIT_MEM2(ptr, SLJIT_R0), 2, SLJIT_R3, 0);
                break;
            default:
                sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_MEM2(ptr, SLJIT_R0), 3, O(b));
                break;
            }
            struct sljit_label *skip = sljit_emit_label(c);
            sljit_set_label(out, skip);
            sljit_set_label(frac, skip);
            break;
        }
        case K_FILL:
            sljit_emit_op2(c, SLJIT_ADD, SLJIT_R0, 0, SLJIT_S1, 0, SLJIT_IMM, (sljit_sw)o->c * sizeof(karr));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS2V(P, F64), SLJIT_IMM, (sljit_sw)o->fn);
            break;
        case K_JMP:
            jumps[k] = sljit_emit_jump(c, SLJIT_JUMP);
            break;
        case K_JNOTLT:
            if (a.r & SLJIT_MEM) {
                sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
                a = (opnd){SLJIT_FR0, 0};
            }
            jumps[k] = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_GREATER_EQUAL, O(a), O(b));
            break;
        case K_JNOT: {
            static const sljit_s32 inverse[] = {
                SLJIT_UNORDERED_OR_GREATER_EQUAL, /* !(a < b) */
                SLJIT_UNORDERED_OR_GREATER,       /* !(a <= b) */
                SLJIT_UNORDERED_OR_LESS_EQUAL,    /* !(a > b) */
                SLJIT_UNORDERED_OR_LESS,          /* !(a >= b) */
                SLJIT_UNORDERED_OR_NOT_EQUAL,     /* !(a == b) */
                SLJIT_ORDERED_EQUAL,              /* !(a != b) */
            };
            if (a.r & SLJIT_MEM) {
                sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
                a = (opnd){SLJIT_FR0, 0};
            }
            jumps[k] = sljit_emit_fcmp(c, inverse[o->c], O(a), O(b));
            break;
        }
        case K_JFALSE:
            sljit_emit_fset64(c, SLJIT_FR1, 0.0);
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
            jumps[k] = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_EQUAL, SLJIT_FR0, 0, SLJIT_FR1, 0);
            break;
        case K_INCLT:
            sljit_emit_fset64(c, SLJIT_FR1, 1.0);
            sljit_emit_fop2(c, SLJIT_ADD_F64, O(a), O(a), SLJIT_FR1, 0);
            if (a.r & SLJIT_MEM) {
                sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, O(a));
                a = (opnd){SLJIT_FR0, 0};
            }
            jumps[k] = sljit_emit_fcmp(c, SLJIT_F_LESS, O(a), O(b));
            break;
        case K_RET:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_RETURN_FREG, 0, O(a));
            sljit_emit_return(c, SLJIT_MOV_F64, SLJIT_RETURN_FREG, 0);
            break;
        }
    }
    for (size_t k = 0; k < n; k++)
        if (jumps[k])
            sljit_set_label(jumps[k], labels[ops[k].t]);

    void *made = sljit_generate_code(c, 0, NULL);
    sljit_free_compiler(c);
    free(labels);
    free(jumps);
    free(target);
    free(x.loc);
    *code = made;
    return (kfn)made;
}

void kjit_free(void *code)
{
    sljit_free_code(code, NULL);
}
