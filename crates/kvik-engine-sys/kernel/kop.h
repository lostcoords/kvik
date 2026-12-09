/* The kernel IR: kernel.c writes it from QuickJS bytecode, jit.c compiles it with SLJIT. */
#ifndef KOP_H
#define KOP_H

#include <stddef.h>
#include <stdint.h>

enum {
    K_MOV, K_ADD, K_SUB, K_MUL, K_DIV, K_NEG, K_ABS,
    K_CALL1, K_CALL2, K_LOADI, K_STOREI, K_FILL,
    K_JMP, K_JNOTLT, K_JFALSE, K_INCLT, K_RET,
    K_MIN, K_MAX, K_INT32, K_AND, K_OR, K_SHL,
    K_XOR, K_SAR, K_SHR, K_IMUL,
    K_JNOT, /* jump when !(a <cond c> b) */
};

/* The conditions of K_JNOT, in the c field. */
enum { KC_LT, KC_LE, KC_GT, KC_GE, KC_EQ, KC_NE };

typedef struct {
    uint32_t kind;
    uint16_t d, a, b, c;
    uint32_t t;
    void *fn;
} kop;

typedef struct {
    float *ptr;
    size_t len;
} karr;

typedef double (*kfn)(double *regs, karr *arrays);

/* The element type of an array slot. */
enum { KA_F32, KA_I32, KA_F64 };

kfn kjit_compile(const kop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type, void **code);
void kjit_free(void *code);

#endif
