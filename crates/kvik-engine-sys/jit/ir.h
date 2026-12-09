/* The IR of the JIT: compile.c writes it from QuickJS bytecode, codegen.c compiles it with SLJIT. */
#ifndef KOP_H
#define KOP_H

#include <stddef.h>
#include <stdint.h>

enum {
    IR_MOV, IR_ADD, IR_SUB, IR_MUL, IR_DIV, IR_NEG, IR_ABS,
    IR_CALL1, IR_CALL2, IR_LOADI, IR_STOREI, IR_FILL,
    IR_JMP, IR_JFALSE, IR_RET,
    IR_MIN, IR_MAX, IR_AND, IR_OR, IR_SHL,
    IR_XOR, IR_SAR, IR_SHR, IR_IMUL,
    IR_JNOT, /* jump when !(a <cond c> b) */
};

/* The conditions of IR_JNOT, in the c field. */
enum { IRC_LT, IRC_LE, IRC_GT, IRC_GE, IRC_EQ, IRC_NE };

typedef struct {
    uint32_t kind;
    uint16_t d, a, b, c;
    uint32_t t;
    void *fn;
} irop;

typedef struct {
    float *ptr;
    size_t len;
} irarr;

typedef double (*irfn)(double *regs, irarr *arrays);

/* The element type of an array slot. */
enum { IRA_F32, IRA_I32, IRA_F64 };

irfn kj_codegen(const irop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type, void **code);
void kj_free_code(void *code);

#endif
