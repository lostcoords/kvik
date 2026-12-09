/* A baseline JIT of the kernel ops on SLJIT: each VM register stays in memory (regs[]), each op loads its operands,
   computes, and stores. Ops with JS semantics that are not plain IEEE (min, max, round, ToInt32, ...) call the Rust
   helpers, so results stay bit-identical to the interpreter. */

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

#include "sljitLir.h"

enum {
    K_MOV, K_ADD, K_SUB, K_MUL, K_DIV, K_NEG, K_ABS,
    K_CALL1, /* d = f1(a) */
    K_CALL2, /* d = f2(a, b) */
    K_LOADI, K_STOREI, K_FILL,
    K_JMP, K_JNOTLT, K_JFALSE, K_INCLT, K_RET,
};

typedef struct {
    uint32_t kind;
    uint16_t d, a, b, c; /* c: array slot or dflt */
    uint32_t t;          /* jump target */
    void *fn;            /* helper of K_CALL1, K_CALL2, K_FILL */
} kop;

typedef struct {
    float *ptr;
    size_t len;
} karr;

typedef double (*kfn)(double *regs, karr *arrays);

#define REG(i) SLJIT_MEM1(SLJIT_S0), (sljit_sw)(i) * 8

/* Load arrays[slot] into R1 (ptr) and R2 (len), and the index regs[i] into R0. */
static void addr(struct sljit_compiler *c, uint16_t slot, uint16_t i)
{
    sljit_emit_op1(c, SLJIT_MOV_P, SLJIT_R1, 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)slot * sizeof(karr));
    sljit_emit_op1(c, SLJIT_MOV, SLJIT_R2, 0, SLJIT_MEM1(SLJIT_S1), (sljit_sw)slot * sizeof(karr) + sizeof(float *));
    sljit_emit_fop1(c, SLJIT_CONV_SW_FROM_F64, SLJIT_R0, 0, REG(i));
}

kfn kjit_compile(const kop *ops, size_t n, void **code)
{
    struct sljit_compiler *c = sljit_create_compiler(NULL);
    if (!c)
        return NULL;
    struct sljit_label **labels = calloc(n + 1, sizeof *labels);
    struct sljit_jump **jumps = calloc(n, sizeof *jumps);
    char *target = calloc(n + 1, 1);
    for (size_t k = 0; k < n; k++) {
        uint32_t kind = ops[k].kind;
        if (kind == K_JMP || kind == K_JNOTLT || kind == K_JFALSE || kind == K_INCLT)
            target[ops[k].t] = 1;
    }

    sljit_emit_enter(c, 0, SLJIT_ARGS2(F64, P, P), 3 | SLJIT_ENTER_FLOAT(2), 2, 0);

    for (size_t k = 0; k < n; k++) {
        const kop *o = &ops[k];
        if (target[k])
            labels[k] = sljit_emit_label(c);
        switch (o->kind) {
        case K_MOV:
            sljit_emit_fop1(c, SLJIT_MOV_F64, REG(o->d), REG(o->a));
            break;
        case K_ADD:
            sljit_emit_fop2(c, SLJIT_ADD_F64, REG(o->d), REG(o->a), REG(o->b));
            break;
        case K_SUB:
            sljit_emit_fop2(c, SLJIT_SUB_F64, REG(o->d), REG(o->a), REG(o->b));
            break;
        case K_MUL:
            sljit_emit_fop2(c, SLJIT_MUL_F64, REG(o->d), REG(o->a), REG(o->b));
            break;
        case K_DIV:
            sljit_emit_fop2(c, SLJIT_DIV_F64, REG(o->d), REG(o->a), REG(o->b));
            break;
        case K_NEG:
            sljit_emit_fop1(c, SLJIT_NEG_F64, REG(o->d), REG(o->a));
            break;
        case K_ABS:
            sljit_emit_fop1(c, SLJIT_ABS_F64, REG(o->d), REG(o->a));
            break;
        case K_CALL1:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, REG(o->a));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS1(F64, F64), SLJIT_IMM, (sljit_sw)o->fn);
            sljit_emit_fop1(c, SLJIT_MOV_F64, REG(o->d), SLJIT_RETURN_FREG, 0);
            break;
        case K_CALL2:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, REG(o->a));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR1, 0, REG(o->b));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS2(F64, F64, F64), SLJIT_IMM, (sljit_sw)o->fn);
            sljit_emit_fop1(c, SLJIT_MOV_F64, REG(o->d), SLJIT_RETURN_FREG, 0);
            break;
        case K_LOADI: {
            /* d = arrays[c][a] ?? regs[b], index proven an integer */
            addr(c, o->c, o->a);
            struct sljit_jump *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, SLJIT_R2, 0);
            sljit_emit_fop1(c, SLJIT_MOV_F32, SLJIT_FR0, 0, SLJIT_MEM2(SLJIT_R1, SLJIT_R0), 2);
            sljit_emit_fop1(c, SLJIT_CONV_F64_FROM_F32, SLJIT_FR0, 0, SLJIT_FR0, 0);
            struct sljit_jump *done = sljit_emit_jump(c, SLJIT_JUMP);
            sljit_set_label(out, sljit_emit_label(c));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, REG(o->b));
            sljit_set_label(done, sljit_emit_label(c));
            sljit_emit_fop1(c, SLJIT_MOV_F64, REG(o->d), SLJIT_FR0, 0);
            break;
        }
        case K_STOREI: {
            /* arrays[c][a] = regs[b] */
            addr(c, o->c, o->a);
            struct sljit_jump *out = sljit_emit_cmp(c, SLJIT_GREATER_EQUAL, SLJIT_R0, 0, SLJIT_R2, 0);
            sljit_emit_fop1(c, SLJIT_CONV_F32_FROM_F64, SLJIT_FR0, 0, REG(o->b));
            sljit_emit_fop1(c, SLJIT_MOV_F32, SLJIT_MEM2(SLJIT_R1, SLJIT_R0), 2, SLJIT_FR0, 0);
            sljit_set_label(out, sljit_emit_label(c));
            break;
        }
        case K_FILL:
            sljit_emit_op2(c, SLJIT_ADD, SLJIT_R0, 0, SLJIT_S1, 0, SLJIT_IMM, (sljit_sw)o->c * sizeof(karr));
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, REG(o->a));
            sljit_emit_icall(c, SLJIT_CALL, SLJIT_ARGS2V(P, F64), SLJIT_IMM, (sljit_sw)o->fn);
            break;
        case K_JMP:
            jumps[k] = sljit_emit_jump(c, SLJIT_JUMP);
            break;
        case K_JNOTLT:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, REG(o->a));
            jumps[k] = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_GREATER_EQUAL, SLJIT_FR0, 0, REG(o->b));
            break;
        case K_JFALSE:
            sljit_emit_fset64(c, SLJIT_FR1, 0.0);
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_FR0, 0, REG(o->a));
            jumps[k] = sljit_emit_fcmp(c, SLJIT_UNORDERED_OR_EQUAL, SLJIT_FR0, 0, SLJIT_FR1, 0);
            break;
        case K_INCLT:
            sljit_emit_fset64(c, SLJIT_FR1, 1.0);
            sljit_emit_fop2(c, SLJIT_ADD_F64, SLJIT_FR0, 0, REG(o->a), SLJIT_FR1, 0);
            sljit_emit_fop1(c, SLJIT_MOV_F64, REG(o->a), SLJIT_FR0, 0);
            jumps[k] = sljit_emit_fcmp(c, SLJIT_F_LESS, SLJIT_FR0, 0, REG(o->b));
            break;
        case K_RET:
            sljit_emit_fop1(c, SLJIT_MOV_F64, SLJIT_RETURN_FREG, 0, REG(o->a));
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
    *code = made;
    return (kfn)made;
}

void kjit_free(void *code)
{
    sljit_free_code(code, NULL);
}
