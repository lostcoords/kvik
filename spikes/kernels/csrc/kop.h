/* The kernel IR shared by the front ends and csrc/jit2.c. */
#ifndef KOP_H
#define KOP_H

#include <stddef.h>
#include <stdint.h>

enum {
    K_MOV, K_ADD, K_SUB, K_MUL, K_DIV, K_NEG, K_ABS,
    K_CALL1, K_CALL2, K_LOADI, K_STOREI, K_FILL,
    K_JMP, K_JNOTLT, K_JFALSE, K_INCLT, K_RET,
    K_MIN, K_MAX, K_INT32, K_AND, K_OR, K_SHL,
};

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

kfn kjit2_compile(const kop *ops, size_t n, int nregs, const uint8_t *livein, void **code);

#endif
