/* The IR of the JIT: compile.c writes it from QuickJS bytecode, codegen.c compiles it with SLJIT. */
#ifndef KVIK_JIT_IR_H
#define KVIK_JIT_IR_H

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

/* The JIT does not recover from a failed allocation (each size is above 0): it aborts, as the Rust side of kvik does.
   Executable memory is the exception: a W^X policy may refuse it, and the interpreter runs on. */
static inline void *ir_must(void *p)
{
    if (!p)
        abort();
    return p;
}

/* The ops. Registers hold doubles. The register allocation of codegen.c holds two rules of the code that compile.c
   writes: each register is written before it is read, in the order of the ops, unless it is read at entry (livein);
   and each loop head is first reached from above, by the op before it or a jump forward. IR_LOADI, IR_STOREI, and
   IR_FILL take a typed-array slot, IR_CHAR a string slot, and IR_LOADJ, IR_STOREJ, and IR_LOADA a plain-array or
   record slot. */
enum {
    IR_MOV, IR_ADD, IR_SUB, IR_MUL, IR_DIV, IR_NEG, IR_ABS,
    IR_CALL1, IR_CALL2, IR_LOADI, IR_STOREI, IR_FILL,
    IR_JMP, IR_JFALSE, IR_RET,
    IR_MIN, IR_MAX, IR_AND, IR_OR, IR_SHL,
    IR_XOR, IR_SAR, IR_SHR, IR_IMUL,
    IR_JNOT,  /* jump when !(a <cond c> b) */
    IR_LOADJ, /* d = element a of the array of slot c when it is one (and a number, for a plain array), else exit t */
    IR_LEN,   /* d = the length of the array of slot c */
    IR_LEAVE, /* exit t: an operation outside the subset, on a path that may not run */
    IR_CHAR,  /* d = element trunc(a) of the string of slot c (a NaN index is 0), or regs[b] past its ends */
    IR_ASET,  /* array slot c holds the array of slot a: a write of an array to a variable */
    IR_STOREJ, /* element a of the plain array of slot c takes the number regs[b] when it holds a number, else exit t */
    IR_LOADA, /* array slot c holds element a of the plain array of slot b, and d = 1, when it is an array, a string,
                 or a plain object (its property values) of the kind of slot c (fn checks it, as an entry does), else
                 d = 0 */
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
    void *obj; /* the JSObject of a typed or plain array, which IR_ASET moves with it */
} irarr;

#define IR_MAX_ARRAYS 64
/* The code may use regs[nregs .. nregs + IR_SAVE_SLOTS) to save its scratch registers around the interrupt poll. */
#define IR_SAVE_SLOTS 32

/* The element type of an array slot. */
enum { IRA_F32, IRA_I32, IRA_F64, IRA_U8, IRA_I8, IRA_U16, IRA_I16, IRA_U32, IRA_U8C, IRA_JSV };

/* The JSValue of QuickJS-NG on a 64-bit target, the element of a plain array (IRA_JSV): 16 bytes, the tag at 8. */
#define IR_JSV_SHIFT 4
#define IR_JSV_TAG 8
enum { IR_TAG_INT = 0, IR_TAG_FLOAT64 = 8 };

/* How a run of the code ends: it returned `ret`, an interrupt stopped it (its error is pending), or it left for the
   interpreter at exit `exit`. Exit 0 runs the call again from the start (the code wrote nothing); another exit goes on
   from where the code left, with the registers that the exit names in memory. */
enum { IR_OK, IR_STOP, IR_BAIL };

/* The registers whose values an exit gives the interpreter. */
typedef struct {
    uint16_t *regs;
    int n;
} irexit;

/* What the code reads and writes: its registers, its return value, the interrupt counter of the context and the poll
   that each loop head calls when the counter runs out (non-zero: stop), and its arrays. */
typedef struct irenv {
    double *regs;
    double ret;
    int *counter;
    int (*poll)(struct irenv *);
    void *link; /* the return address of the shared slow path of ToInt32 */
    void *owner; /* the compiled function, for the checks of IR_LOADA */
    int exit;   /* the exit that the code took, for IR_BAIL */
    irarr arrays[IR_MAX_ARRAYS];
} irenv;

/* Run the code: one of IR_OK, IR_STOP, IR_BAIL. */
typedef int (*irfn)(irenv *env);

/* How a compile ends: IR_OK with the code in *fn and its size in *size, or IR_NO_EXEC when the system refused
   executable memory (a W^X policy, which no later compile escapes). */
enum { IR_NO_EXEC = 1 };
/* livein of each register: 1 read at entry, 2 a constant, 4 lives out (in memory when the code ends or stops). */
int kj_codegen(const irop *ops, size_t n, int nregs, const uint8_t *livein, const uint8_t *arr_type, const irexit *exits,
               irfn *fn, size_t *size);
void kj_free_code(irfn code);
/* Give back the executable memory that freed code left. */
void kj_free_unused(void);

#endif
