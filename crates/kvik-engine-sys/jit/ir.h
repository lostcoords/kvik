/* The IR of the JIT: compile.c writes it from QuickJS bytecode, codegen.c compiles it with SLJIT. */
#ifndef KVIK_JIT_IR_H
#define KVIK_JIT_IR_H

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

#define IR_MAX_ARRAYS 32
/* The code may use regs[nregs .. nregs + IR_SAVE_SLOTS) to save its scratch registers around the interrupt poll. */
#define IR_SAVE_SLOTS 32

typedef double (*irfn)(double *regs, irarr *arrays);

/* The element type of an array slot. */
enum { IRA_F32, IRA_I32, IRA_F64 };

/* The interrupt poll of the code: each loop head decrements *counter, and calls poll(this) when it reaches 0; a
   non-zero result ends the code. It sits at `offset` bytes from the arrays that the code gets. */
typedef struct irpoll {
    int *counter;
    int (*poll)(struct irpoll *);
} irpoll;

/* Compile ops into machine code; NULL when SLJIT failed (no executable memory). `*size` is the size of the code. */
irfn kj_codegen(const irop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type,
                ptrdiff_t poll_offset, void **code, size_t *size);
void kj_free_code(void *code);
/* Give back the executable memory that freed code left. */
void kj_free_unused(void);

#endif
