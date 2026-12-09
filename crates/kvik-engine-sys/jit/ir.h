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
    IR_JNOT,  /* jump when !(a <cond c> b) */
    IR_LOADJ, /* d = element a of the plain array of slot c, or b (IR_NONE: none) for undefined and null; else bail */
    IR_LEN,   /* d = the length of the array of slot c */
};

/* No register: IR_LOADJ with no default. */
#define IR_NONE 0xffff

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

/* The element type of an array slot. */
enum { IRA_F32, IRA_I32, IRA_F64, IRA_U8, IRA_I8, IRA_U16, IRA_I16, IRA_U32, IRA_U8C, IRA_JSV };

/* The JSValue of QuickJS-NG on a 64-bit target, the element of a plain array (IRA_JSV): 16 bytes, the tag at 8. */
#define IR_JSV_SHIFT 4
#define IR_JSV_TAG 8
enum { IR_TAG_INT = 0, IR_TAG_NULL = 2, IR_TAG_UNDEFINED = 3, IR_TAG_FLOAT64 = 8 };

/* How a run of the code ends: it returned `ret`, an interrupt stopped it (its error is pending), or a value outside
   the subset sent the call back to the interpreter, which runs it from the start (the code wrote nothing). */
enum { IR_OK, IR_STOP, IR_BAIL };

/* What the code reads and writes: its registers, its return value, the interrupt counter of the context and the poll
   that each loop head calls when the counter runs out (non-zero: stop), and its arrays. */
typedef struct irenv {
    double *regs;
    double ret;
    int *counter;
    int (*poll)(struct irenv *);
    void *link; /* the return address of the shared slow path of ToInt32 */
    irarr arrays[IR_MAX_ARRAYS];
} irenv;

/* Run the code: one of IR_OK, IR_STOP, IR_BAIL. */
typedef int (*irfn)(irenv *env);

/* How a compile ends: IR_OK with the code in *fn and its size in *size, or a failed allocation of memory or of
   executable memory (a W^X policy, which no later compile escapes). */
enum { IR_NO_MEMORY = 1, IR_NO_EXEC };
int kj_codegen(const irop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type, irfn *fn,
               size_t *size);
void kj_free_code(irfn code);
/* Give back the executable memory that freed code left. */
void kj_free_unused(void);

#endif
