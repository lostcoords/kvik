/* The JIT (KVIK-61): a JS function whose code fits a numeric subset runs as machine code.

   kvik.c includes this file after quickjs.c, so the internals of QuickJS are plain C structs here. JS_CallInternal
   calls kvik_jit_call for each call of a bytecode function (patches/0001-jit-hooks.patch). After a few calls, the
   function is translated from its bytecode into the IR of ir.h and compiled by codegen.c with SLJIT. Later calls run the machine code when the guards hold: the kinds of the arguments, captured variables, and fields,
   and the Math functions and methods it calls. Anything else runs in the interpreter as before.

   The subset: numbers and booleans, default parameters, typed arrays (each class but the BigInt and Float16 ones) and
   plain arrays of numbers, read, written, filled, and measured, flat strings read with charCodeAt, plain objects of a
   fixed shape, and as the elements of a plain array, plain objects of one shape (records, whose fields are read where
   the shape puts them), object and array literals that stay in the code (values, read by destructuring), Math
   functions, loops (for-of loops over plain arrays, their entries(), and literals of numbers too),
   calls to other functions of the subset (inlined), `this` in a method call on an object that the code inlined,
   captured variables, and closures that the code makes and only calls (inlined: they read the variables of their maker
   and write numbers to them, and an exit makes them again in the frame of their maker). A local may hold a number or undefined:
   tests for undefined or null read its flag; other reads leave when it holds undefined. No closure that escapes (in a
   field, returned, given to native code), and no exceptions.

   Code meets an operation outside the subset, or a read past the end of an array, at an exit: the interpreter goes on
   from there in the frame of the call, with one frame for each inlined function, as compiled code left them.

   kvik_jit_configure turns the JIT off (kvik --jitless) and turns on the report of report.c (--jit-report).
   KVIK_JIT_LOG=1 prints each decision to stderr, and KVIK_JIT_MIN_OPS sets the smallest function that compiles.

   The policy: when to compile, and how much. Each number is a constant below; change it here, with its reason.
   - Compile at the 2nd call (kj_waits), specialized on the kinds of that call. A method JIT with guards can compile
     early, because a refusal costs microseconds and a wrong guess only fails a guard. (LuaJIT, a tracing JIT, waits for
     56 loop iterations; V8 waits for about 400 calls, until its type feedback settles.)
   - A function under kj_min_ops IR ops with no loop stays in the interpreter: the entry of compiled code costs more.
   - A run misses when a guard fails, or when the code leaves before it polled at loop heads KJ_LOOP_RUN times. Code
     that missed more than KJ_DROP_MISSES times in a row, or more than that and more often than it held, is dropped.
     After a phase in which it held more often than it missed (the kinds of its calls changed), it compiles again for
     the new kinds. Code whose runs mostly left stays in the interpreter: a new compile would take the same path out.
     A refusal or another drop retries at the 64th and 1024th call (kinds of early calls differ, as a null before the
     first frame), then the function stays in the interpreter for good.
   - Inlining: KJ_MAX_DEPTH levels, and KJ_SMALL_BYTECODE-sized callees two more. A call past it is an exit on a path
     that may not run, else the function is refused.
   - One function: at most KJ_MAX_OPS IR ops and KJ_MAX_REGS registers, so a compile stays in the milliseconds.
     At most KJ_MAX_WIDE locals widen to a number or undefined, with one translation retry per local.
   - All compiled code: KJ_CODE_BUDGET bytes, then no function compiles any more.
   - A hot loop of a function that the interpreter runs (a top level, a main(), a function outside the subset) compiles
     by itself, from its head to the code after it, for the variables of its frame (OSR: on-stack replacement, as
     V8 and LuaJIT do at a jump back). Later jumps back to its head enter its code, which leaves for the interpreter at
     the code after the loop, in the same frame. See kvik_jit_loop. */

#include <pthread.h>
#include <stdarg.h>
#include <stdatomic.h>

#include "ir.h"
#include "report.c"

_Static_assert(sizeof(JSValue) == 1 << IR_JSV_SHIFT && offsetof(JSValue, tag) == IR_JSV_TAG,
               "the code reads the elements of a plain array as ir.h says");
_Static_assert(JS_TAG_INT == IR_TAG_INT && JS_TAG_FLOAT64 == IR_TAG_FLOAT64, "the tags of ir.h");
_Static_assert(sizeof(JSProperty) == sizeof(JSValue) && offsetof(JSProperty, u.value) == 0,
               "the code reads the fields of a plain object as the elements of a plain array");

/* The name of each opcode of the final bytecode, for the log and the report. */
static const char *const kj_opnames[OP_COUNT] = {
#define FMT(f)
#define DEF(id, size, n_pop, n_push, f) [OP_##id] = #id,
#define def(id, size, n_pop, n_push, f)
#include "quickjs-opcode.h"
#undef def
#undef DEF
#undef FMT
};

#define KJ_MAX_STACK 64
#define KJ_MAX_LITS 16
#define KJ_MAX_LIT_FIELDS 16
#define KJ_MAX_ARRAYS IR_MAX_ARRAYS
#define KJ_MAX_DEPTH 4
#define KJ_SMALL_BYTECODE 128
#define KJ_MAX_LOCALS 256
#define KJ_MAX_CAPS 128
#define KJ_MAX_PROPS 16
#define KJ_MAX_PARAMS 16
#define KJ_MAX_OBJS 16
#define KJ_MAX_FIELDS 64
#define KJ_MAX_WIDE 8
#define KJ_MAX_CLOS 16
#define KJ_MAX_CLOS_VARS 64
/* Register numbers are 16 bits; the caps keep a huge function (or N^depth inlining) out, and its compile short. */
#define KJ_MAX_REGS 32768
#define KJ_MAX_OPS 16384

/* kvik_jit_state of a function: 0 while its calls are counted, then compiled code, or never again. */
enum { KS_READY = 1, KS_NEVER = 2 };
/* What a function returns; KR_NONE: no path returns, each one leaves for the interpreter; KR_LIT: an object literal of
   the code (an inlined function only). */
enum { KR_NUM, KR_BOOL, KR_UNDEF, KR_NONE, KR_LIT };
/* The arr_cls of a string slot: no class has these ids. */
enum { KJ_CLS_STR8 = 0xfffe, KJ_CLS_STR16 = 0xffff };
/* What kj_left decided about code that missed: none, a drop that uses one of the tries (the code missed more often
   than it held), a drop for good (its runs mostly left: a new compile would take the same path out), or a drop after
   a phase in which the code held more often than it missed, whose next compile uses no try. */
enum { KD_KEEP, KD_RETRY, KD_NEVER, KD_AGAIN };
/* A function compiles at its second call, with the kinds of the values of that call. When its code is dropped, or a
   kind stopped it (early calls may see another kind, as a null before the first frame), it tries again at its 64th
   call, then at its 1024th, then stays in the interpreter. The tries count in the top byte of kvik_jit_calls. */
static const uint32_t kj_waits[] = {2, 64, 1024};
#define KJ_TRIES (sizeof kj_waits / sizeof kj_waits[0])
/* A loop compiles after this many jumps back to its head (LuaJIT's hotloop is 56), and after a kind stopped it, at 32
   and 1024 times that. Until a loop of the function has code, the interpreter calls the JIT at about every
   KJ_LOOP_SAMPLE-th jump back of the function (4 to 12, at random: with a fixed period, nested loops whose jumps divide
   it would give each call to the same loop), and gives the count to the loop of that jump; then at each one. */
static const uint32_t kj_loop_waits[] = {56, 56 << 5, 56 << 10};
#define KJ_LOOP_SAMPLE 8
/* A run that leaves before it polled at loop heads this many times is a miss: an entry checks the guards, and an exit
   boxes the values of its frames again. */
#define KJ_LOOP_RUN 8
_Static_assert(sizeof kj_loop_waits == sizeof kj_waits, "a loop tries as often as a function");
/* Compiled code is dropped when it missed more than this many times in a row (the kinds of its calls changed for
   good), or more than this many times and more often than it held. */
#define KJ_DROP_MISSES 256
/* Compiled code whose guards failed at each of its first calls is "missed" in the log and the report. */
#define KJ_MISSED 8
_Static_assert(KJ_MAX_ARRAYS <= 64, "fills is a mask of 64 array slots");
_Static_assert(KJ_MAX_PARAMS <= KJ_MAX_ARRAYS, "each parameter can be an array");

typedef enum {
    V_NUM, V_ARR, V_MATH, V_MATHFN, V_FILL, V_FUNC, V_CMP, V_UNDEF, V_NULL, V_NONE, V_OBJ, V_STR, V_CHARAT, V_LIT, V_ITER,
    V_NEXT, V_CATCH, /* the next method of an array iterator, and the catch offset, under it on the stack */
    V_KEEP, /* a variable of the frame of a loop that the code leaves alone: its value at entry, input r */
    V_ENTRIES, /* a.entries of the plain array of slot r, before its call */
    V_REC, /* a plain object of the shape of record slot r, whose fields are the elements of the slot */
    V_CLOS /* closure r, which the code made (kclos), and only calls */
} vkind;

/* A value on the stack of the translation. */
typedef struct {
    vkind k;
    uint16_t r;     /* V_NUM: register; V_ARR, V_FILL, V_STR, V_CHARAT: array slot; V_FUNC: the capture; V_OBJ: object;
                       V_LIT: literal; V_ITER: literal, or array slot when cb is 1 or 2 */
    uint8_t isbool; /* V_NUM */
    uint8_t known;  /* V_NUM: a boolean that the translation knows, `kval` */
    uint8_t kval;
    uint8_t cond;   /* V_CMP: ca <cond> cb */
    uint8_t neg;    /* V_CMP: !(ca <cond> cb), which is not the inverse condition when an operand is NaN */
    uint8_t none;   /* V_NONE: NONE_UNDEF, NONE_UNINIT, or NONE_UNKNOWN */
    uint8_t pairs;  /* V_ITER: an iterator of a.entries(), whose elements are [index, element] */
    uint8_t orundef; /* V_NUM: a variable that holds a number or undefined (kwide): register ur is 1 when undefined */
    uint16_t ur;
    uint16_t ca, cb; /* V_CMP; V_ITER: cb 0 for a literal, 1 for a plain array with ca the index of its next element
                        (or KJ_DONE); in a for-of loop, that index in register ca: 2 for a plain array, 3 for a
                        literal */
    JSObject *obj;  /* V_MATH, V_MATHFN, V_FUNC, V_CHARAT */
} sv;

/* The index of an array iterator that ran past the end. */
#define KJ_DONE 0xffff

/* An object or array literal that the code makes and reads but never lets go (scalar replacement): its fields, in the
   order that define_field gave them, or its elements. A number has a register of its own, so the literal never
   changes. */
typedef struct {
    int n;
    int arr; /* an array literal: no atoms */
    JSAtom atoms[KJ_MAX_LIT_FIELDS];
    sv vals[KJ_MAX_LIT_FIELDS];
} klit;

/* What a variable with no value holds in the interpreter: undefined (a var before its first write), uninitialized (a
   let before its declaration), or a value that the translation does not know (two kinds met at a join). */
enum { NONE_UNDEF, NONE_UNINIT, NONE_UNKNOWN };

/* A frame that an exit gives the interpreter: the bytecode, where it goes on (the op that left, or the call op of a
   caller that inlined the next level), and its variables and stack. */
typedef struct {
    JSFunctionBytecode *b;
    int pc;
    int nargs, nvars, sp;
    sv *v; /* the variables, then the stack */
} klevel;

/* An exit: the frames from the called function in to the one that left, and the registers that they read. */
typedef struct {
    int nlev;
    klevel *lev;
    irexit regs;
    int taken; /* the log said that the code took it */
    char *why; /* what the interpreter does there, for the log and the report */
} kexit;

/* A captured variable that each entry reads: from the var_refs of the called function (src -1) or of a function
   that an earlier capture holds; or input idx of the entry (src KC_IN): an argument of the call that holds a function,
   or a variable of the frame of a loop; or field idx (src KC_FIELD). */
#define KC_IN (-2)
#define KC_FIELD (-3)
/* In the order of the captures and fields that an entry reads: a field. */
#define KJ_FIELD_BIT 0x8000
typedef struct {
    int src;
    uint16_t idx;
    uint8_t kind;          /* V_NUM (isbool for a boolean), V_ARR, V_STR, V_FUNC, V_OBJ */
    uint8_t isbool;
    uint8_t written;       /* V_NUM: written back when the code ends or stops */
    int16_t same;          /* V_NUM, V_ARR: an earlier capture of the same variable, whose register or slot this one
                              shares, or -1 */
    uint16_t r;            /* V_NUM: register; V_ARR, V_STR: array slot; V_OBJ: object */
    JSFunctionBytecode *b; /* V_FUNC: the code that was inlined; the compiled code holds it */
} kcap;

/* A field of an object that the code reads or writes: its slot in the shape that the code holds. */
typedef struct {
    uint16_t obj;    /* the object */
    uint32_t slot;
    uint8_t kind;    /* V_NUM (isbool for a boolean), V_ARR, V_STR, V_OBJ */
    uint8_t isbool;
    uint8_t written; /* V_NUM: written back when the code ends or stops */
    uint16_t r;      /* V_NUM: register; V_ARR, V_STR: array slot; V_OBJ: object */
} kfield;

/* A property that a guard looks up at each entry: obj[atom] is a data property that holds `expect`, or with expect
   NULL, obj has no own property atom. */
typedef struct {
    JSObject *obj;
    JSAtom atom;
    JSObject *expect;
} kprop;

/* A closure that the code makes (fclosure) and calls, inlined: its bytecode, a constant of the function that made it,
   and the frame of that function, whose variables it reads. It never leaves the code but at an exit, where the frame of
   its maker makes it again (kvik_jit_resume). */
typedef struct {
    JSFunctionBytecode *b;
    JSAtom name; /* the name that set_name gives it, an atom of its maker's bytecode, or JS_ATOM_NULL */
    struct F *maker;
} kclos;

/* What an entry takes from input i: argument i of a call, or variable i of the frame of a loop (its arguments, then its
   locals). */
typedef struct {
    uint8_t kind;   /* V_NUM (isbool for a boolean), V_ARR, V_STR, V_OBJ, V_UNDEF, V_NULL, V_NONE (uninitialized), V_FUNC
                       (its capture checks it), or V_KEEP (any value: the code leaves it alone) */
    uint8_t isbool;
    uint8_t dflt;   /* V_NUM: undefined takes `value`, the default of the parameter */
    uint16_t r;     /* register, array slot, or object */
    double value;
} kin;

/* The compiled code of a function, and what each entry checks. */
typedef struct kjfunc {
    irfn fn;
    size_t code_size;
    JSContext *ctx; /* the realm of the function: its interrupt counter and handler */
    JSFunctionBytecode *b; /* the function, for the report */
    int ret; /* what the code returns: KR_NUM, KR_BOOL, KR_UNDEF, or KR_NONE */
    uint64_t hits, misses, bails; /* bails: the misses whose code ran and left for the interpreter */
    uint64_t streak;              /* the misses since the last hit */
    int head;  /* the code of a loop: the offset of its head in the bytecode; -1 for the code of a function */
    int nargs; /* a loop: the arguments of its frame */
    int nins;
    kin *ins;
    JSStackFrame *frame; /* a loop: the frame that this entry took its inputs from */
    uint16_t arr_cls[KJ_MAX_ARRAYS];
    uint64_t temps; /* the slots that no entry takes: an array for a value while the code writes another to its
                       variable, or an element of an array (IR_LOADA checks it) */
    int iterates;   /* the code destructures an array: kj_iter_ok holds */
    uint64_t iters; /* the slots of plain arrays that the code destructures: kj_array_iter_ok holds */
    uint64_t pinned;                 /* the string slots that must hold the text they held at compile time */
    JSString *pins[KJ_MAX_ARRAYS];   /* those strings, held by the code */
    uint64_t fills;   /* the slots whose fill the code calls */
    uint64_t written; /* the slots that the code stores to or fills: their buffer must be mutable */
    uint64_t lengths; /* the slots whose length the code reads */
    uint64_t pairs;   /* the slots whose entries the code calls */
    JSAtom fill, entries;
    JSShape *recs[KJ_MAX_ARRAYS]; /* the shape of the objects of each record slot (V_REC), held by the code */
    kcap *caps;
    int ncaps;
    kprop *props;
    int nprops;
    JSValue *refs; /* the inlined bytecode and the objects that the guards expect: the code holds them */
    int nrefs;
    JSShape **shapes; /* the shape of each object: held, so QuickJS clones it before any change */
    int nobjs;
    kfield *fields;
    int nfields;
    uint16_t *order; /* the captures and fields (KJ_FIELD_BIT) in the order that the entry reads them: parents first */
    int norder;
    uint32_t writes; /* the objects whose fields the code writes: no other object of the code may be one of them */
    int cap_writes;  /* the code writes a captured variable */
    kexit *exits;
    int nexits;
    klit *lits; /* the literals that an exit makes */
    JSFunctionBytecode *clos[KJ_MAX_CLOS]; /* the closures that an exit makes */
    JSAtom clos_names[KJ_MAX_CLOS];
    /* What this entry took, which an exit gives the interpreter: the objects, the variables of the captures, and the
       strings of the array slots. */
    JSObject *objs[KJ_MAX_OBJS];
    JSValue *cells[KJ_MAX_CAPS];
    JSString *strs[KJ_MAX_ARRAYS];
    irenv env;
} kjfunc;

/* A loop of a function that the interpreter runs (OSR, KVIK-93): its jumps back so far, and its compiled code once it
   is hot, which later jumps back to its head enter. */
typedef struct kjloop {
    int head;       /* the offset of the loop head in the bytecode */
    uint32_t backs; /* the jumps back to it, counted toward its next try */
    uint32_t tries; /* the compiles that a kind stopped */
    int never;      /* a compile failed for good, or its code was dropped */
    kjfunc *k;
    struct kjloop *next;
} kjloop;

/* The locals that hold a number or undefined: `let x; for (...) x = i`, undefined at the head of the loop at its entry
   and a number at its jump back. A jump back that finds such a local adds it, and the translation runs again. */
typedef struct {
    JSFunctionBytecode *b[KJ_MAX_WIDE];
    uint16_t local[KJ_MAX_WIDE]; /* the index of the local, after the arguments */
    int n, again;
} kwide;

/* The translation of one function. */
typedef struct {
    JSContext *ctx;
    kwide wide;
    irop *ops;
    int nops, capops;
    int nregs, capregs;
    uint8_t *livein; /* 1: read at entry (parameter or capture), 2: constant */
    double *constv;
    uint16_t *consts; /* the registers of the constants */
    int nconsts, capconsts;
    kjfunc k; /* the parameters, arrays, and fill of the code */
    uint8_t arr_type[KJ_MAX_ARRAYS];
    JSObject *arrobj[KJ_MAX_ARRAYS]; /* the array of each slot in this call */
    uint8_t elems[KJ_MAX_ARRAYS];    /* kj_elements of each plain array slot plus 1, once known: 0 before */
    int narr;
    kcap caps[KJ_MAX_CAPS];
    JSValue *cells[KJ_MAX_CAPS]; /* the variable of each capture in this call */
    int ncaps;
    JSObject *objs[KJ_MAX_OBJS]; /* the objects of this call */
    int nobjs;
    kfield fields[KJ_MAX_FIELDS];
    int nfields;
    uint16_t order[KJ_MAX_CAPS + KJ_MAX_FIELDS];
    int norder;
    JSString *texts[KJ_MAX_ARRAYS]; /* the array slots of string constants, or NULL */
    JSString *strings[KJ_MAX_ARRAYS]; /* the string of each string slot at compile time */
    JSObject *in; /* the inlined function that the translation is in, or NULL in the compiled one or in a closure */
    JSFunctionBytecode *inb; /* the bytecode of the inlined function or closure that the translation is in, or NULL */
    JSAtom inname;           /* the name that set_name gave that closure, or JS_ATOM_NULL */
    kclos clos[KJ_MAX_CLOS];
    int nclos;
    klit lits[KJ_MAX_LITS]; /* the object literals that the code makes and never lets go: values, not objects */
    int nlits;
    kprop props[KJ_MAX_PROPS];
    int nprops;
    char err[200];
    int kinds;  /* the kind of a value of this call stopped the translation: a later call may compile */
    int leave;  /* the operation that stopped the translation is outside the subset: an exit can take its place */
    int nconds; /* the conditional jumps so far: code after one may not run */
    kexit *exits; /* exit 0 runs the call again from the start: it has no frames */
    int nexits, capexits;
    /* A loop: the frame that the interpreter runs it in, and the variables of the frame that a closure captures,
       which the code reads and writes through their cells, as captured variables (vcap[i]). */
    JSStackFrame *sf;
    int head;
    uint8_t *vcap;
} T;

typedef struct {
    int op;
    int pos;
} patch;

/* The state at a jump target: the stack v[0..n), then the variables, as every path into it gives them. */
typedef struct {
    int n;
    sv v[];
} kstate;

typedef struct F {
    JSFunctionBytecode *b;
    JSVarRef **var_refs;
    int src; /* the capture that holds this function, or -1 */
    /* The variables: the parameters var[0..nargs), then the locals. Each holds its value on this path: a number lives in
       its home register, and V_NONE is no value, or one that differs between the paths into here. */
    int nargs, nvars;
    sv *var;
    uint16_t *home;
    uint16_t *uhome; /* the register of each variable of kwide that is 1 when it holds undefined */
    int *posmap;
    kstate **snap;
    uint8_t *head; /* the target of a backward jump */
    patch *patches;
    int npatches;
    int *loop_end;   /* at a loop head: the last backward jump to it */
    int *loop_start; /* at a loop head: the first op of the loop, the head but for a for-of loop, whose body comes
                        before the step that it enters at */
    int depth;
    int inl;
    int clos; /* the closure that this code is, or -1 */
    sv recv; /* `this`: the object that a method call gives, or V_NONE */
    int retlit; /* the object literal that each return of an inlined function gives, or -1 */
    int8_t opaque; /* -1 not known yet; 1: the bytecode has an op through which any variable may be read (kj_dead) */
    /* The caller that inlines this function, and its stack and call op while it does: an exit gives its frame too. */
    struct F *up;
    const sv *cst;
    int csp, cpc;
    uint16_t ret;
    int *rets;
    int nrets;
    int ret_kinds; /* a bit for each KR_ kind that a return gives */
    /* The code of a loop, from its head: lo..hi of the bytecode, and the code outside them leaves for the interpreter. */
    int region, lo, hi;
} F;

static pthread_once_t kj_once = PTHREAD_ONCE_INIT;
static int kj_enabled = 1;
static int kj_log;
/* A function with no loop pays the entry of compiled code at each call: below this many ops, the interpreter wins.
   Measured on Apple arm64 (2026-12-12), calls from the interpreter, compiled time over interpreted: 2 to 3 ops 1.04 to
   1.06, 4 ops 0.98, 5 ops 0.93, 14 ops 0.76, 50 ops 0.48. */
static int kj_min_ops = 4;
/* Set when SLJIT got no executable memory (a W^X policy): no function compiles after that. */
static atomic_int kj_no_memory;
/* The machine code that all functions hold, and the most they may hold. */
static atomic_size_t kj_code_bytes;
#define KJ_CODE_BUDGET ((size_t)16 << 20)

static void kj_settings(void)
{
    const char *l = getenv("KVIK_JIT_LOG");
    kj_log = l && l[0] && l[0] != '0';
    const char *m = getenv("KVIK_JIT_MIN_OPS");
    if (m && *m)
        kj_min_ops = atoi(m);
}

/* Turn the JIT on or off, and the report on, before the first call of a function. */
void kvik_jit_configure(int enabled, int report)
{
    pthread_once(&kj_once, kj_settings);
    kj_enabled = enabled;
    if (report && !kj_report) {
        kj_report = 1;
        atexit(kj_report_print);
    }
}

/* Each loop head of the code comes here when the interrupt counter of the context runs out, as the interpreter does
   at a backward jump: the handler of the runtime may stop the code with the error of an interrupt. */
static int kj_poll(irenv *env)
{
    kjfunc *k = (kjfunc *)((char *)env - offsetof(kjfunc, env));
    return __js_poll_interrupts(k->ctx) != 0;
}

/* What `v` is, for a reason: "a function", "null", and so on. */
static const char *kj_kind(JSValueConst v)
{
    switch (JS_VALUE_GET_TAG(v)) {
    case JS_TAG_OBJECT: {
        JSObject *o = JS_VALUE_GET_OBJ(v);
        if (o->class_id == JS_CLASS_ARRAY)
            return o->fast_array ? "a plain array" : "an array with holes or extra properties";
        if (o->class_id >= JS_CLASS_UINT8C_ARRAY && o->class_id <= JS_CLASS_FLOAT64_ARRAY)
            return "a typed array of a class outside the subset";
        return js_class_has_bytecode(o->class_id) || o->class_id == JS_CLASS_C_FUNCTION ? "a function"
               : o->class_id == JS_CLASS_OBJECT                                         ? "an object"
                                                                                        : "an object of a class";
    }
    case JS_TAG_STRING_ROPE:
        return "a string made by concatenation";
    case JS_TAG_NULL:
        return "null";
    case JS_TAG_SYMBOL:
        return "a symbol";
    case JS_TAG_BIG_INT:
    case JS_TAG_SHORT_BIG_INT:
        return "a BigInt";
    default:
        return "a value outside the subset";
    }
}

/* The first reason that the translation stops. Returns -1. */
__attribute__((format(printf, 2, 3))) static int kj_fail(T *t, const char *fmt, ...)
{
    if (!t->err[0]) {
        va_list ap;
        va_start(ap, fmt);
        vsnprintf(t->err, sizeof t->err, fmt, ap);
        va_end(ap);
        if (t->inb) {
            char name[64];
            if (t->inname != JS_ATOM_NULL)
                JS_AtomGetStr(t->ctx, name, sizeof name, t->inname);
            else
                kj_name(t->ctx, t->inb, t->in, name, sizeof name);
            size_t n = strlen(t->err);
            snprintf(t->err + n, sizeof t->err - n, ", in %s (line %d)", name, t->inb->line_num);
        }
    }
    return -1;
}

static uint16_t kj_reg(T *t)
{
    if (t->nregs == t->capregs) {
        t->capregs = t->capregs ? t->capregs * 2 : 256;
        t->livein = ir_must(realloc(t->livein, t->capregs));
        t->constv = ir_must(realloc(t->constv, t->capregs * sizeof(double)));
    }
    t->livein[t->nregs] = 0;
    t->constv[t->nregs] = 0;
    return (uint16_t)t->nregs++;
}

static uint16_t kj_const(T *t, double v)
{
    for (int i = 0; i < t->nconsts; i++)
        if (!memcmp(&t->constv[t->consts[i]], &v, 8))
            return t->consts[i];
    uint16_t r = kj_reg(t);
    t->livein[r] = 2;
    t->constv[r] = v;
    if (t->nconsts == t->capconsts) {
        t->capconsts = t->capconsts ? t->capconsts * 2 : 64;
        t->consts = ir_must(realloc(t->consts, t->capconsts * sizeof(uint16_t)));
    }
    t->consts[t->nconsts++] = r;
    return r;
}

static int kj_emit(T *t, irop o)
{
    if (t->nops == t->capops) {
        t->capops = t->capops ? t->capops * 2 : 256;
        t->ops = ir_must(realloc(t->ops, t->capops * sizeof(irop)));
    }
    t->ops[t->nops] = o;
    return t->nops++;
}

static irop kj_op(uint32_t kind, uint16_t d, uint16_t a, uint16_t b)
{
    return (irop){.kind = kind, .d = d, .a = a, .b = b};
}

static sv kj_num(uint16_t r)
{
    return (sv){.k = V_NUM, .r = r};
}

/* A number: from an int or a float64 value. */
static int kj_number(JSValueConst v, double *d)
{
    int tag = JS_VALUE_GET_TAG(v);
    if (tag == JS_TAG_INT)
        *d = JS_VALUE_GET_INT(v);
    else if (JS_TAG_IS_FLOAT64(tag))
        *d = JS_VALUE_GET_FLOAT64(v);
    else
        return 0;
    return 1;
}

static int kj_array_type(JSObject *p)
{
    switch (p->class_id) {
    case JS_CLASS_FLOAT32_ARRAY: return IRA_F32;
    case JS_CLASS_INT32_ARRAY: return IRA_I32;
    case JS_CLASS_FLOAT64_ARRAY: return IRA_F64;
    case JS_CLASS_UINT8_ARRAY: return IRA_U8;
    case JS_CLASS_INT8_ARRAY: return IRA_I8;
    case JS_CLASS_UINT16_ARRAY: return IRA_U16;
    case JS_CLASS_INT16_ARRAY: return IRA_I16;
    case JS_CLASS_UINT32_ARRAY: return IRA_U32;
    case JS_CLASS_UINT8C_ARRAY: return IRA_U8C;
    case JS_CLASS_ARRAY: return p->fast_array ? IRA_JSV : -1;
    default: return -1;
    }
}

/* A typed array, or a plain array in its fast form (no holes): v when it is one of the subset, else NULL. */
static JSObject *kj_array(JSValueConst v)
{
    return JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT && kj_array_type(JS_VALUE_GET_OBJ(v)) >= 0 ? JS_VALUE_GET_OBJ(v) : NULL;
}

/* A new array slot. Two sources never share one: they may hold different arrays at a later entry. A record slot holds a
   plain object, whose property values are JSValues as the elements of a plain array. */
static int kj_slot(T *t, JSObject *p)
{
    if (t->narr == KJ_MAX_ARRAYS)
        return -1;
    t->arrobj[t->narr] = p;
    t->arr_type[t->narr] = p->class_id == JS_CLASS_OBJECT ? IRA_JSV : (uint8_t)kj_array_type(p);
    t->k.arr_cls[t->narr] = p->class_id;
    return t->narr++;
}

/* The array slot of a flat string: its code units, read as a Uint8Array or a Uint16Array. Returns -1 when the slots
   ran out. */
static int kj_string_slot(T *t, JSValueConst v)
{
    if (t->narr == KJ_MAX_ARRAYS)
        return -1;
    int wide = JS_VALUE_GET_STRING(v)->is_wide_char;
    t->strings[t->narr] = JS_VALUE_GET_STRING(v);
    t->arrobj[t->narr] = NULL;
    t->arr_type[t->narr] = wide ? IRA_U16 : IRA_U8;
    t->k.arr_cls[t->narr] = wide ? KJ_CLS_STR16 : KJ_CLS_STR8;
    return t->narr++;
}

/* The array slot of the string constant p, one for each string: set when the code is made, and held by it. Returns -1
   when the slots ran out. */
static int kj_text(T *t, JSString *p)
{
    for (int s = 0; s < t->narr; s++)
        if (t->texts[s] == p)
            return s;
    int s = kj_string_slot(t, JS_MKPTR(JS_TAG_STRING, p));
    if (s >= 0)
        t->texts[s] = p;
    return s;
}

static int kj_object(T *t, JSObject *o);

/* An input of the code, which each entry reads and checks: v as a number or a boolean in a register, an array or a
   flat string in a slot of its own, or a plain object (kj_object). Returns 1 with *out set, 0 when v is none of them,
   or -1 when the translation stops. */
static int kj_input(T *t, JSValueConst v, sv *out)
{
    JSObject *p = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
    double d;
    if (JS_VALUE_GET_TAG(v) == JS_TAG_BOOL || kj_number(v, &d)) {
        *out = kj_num(kj_reg(t));
        out->isbool = JS_VALUE_GET_TAG(v) == JS_TAG_BOOL;
        t->livein[out->r] = 1;
        return 1;
    }
    if (p && p->class_id == JS_CLASS_OBJECT && !kj_array(v)) {
        int o = kj_object(t, p);
        *out = (sv){.k = V_OBJ, .r = (uint16_t)o};
        return o < 0 ? -1 : 1;
    }
    int s;
    if (kj_array(v)) {
        s = kj_slot(t, p);
        *out = (sv){.k = V_ARR};
    } else if (JS_VALUE_GET_TAG(v) == JS_TAG_STRING) {
        s = kj_string_slot(t, v);
        *out = (sv){.k = V_STR};
    } else {
        return 0;
    }
    if (s < 0)
        return kj_fail(t, "too many arrays");
    out->r = (uint16_t)s;
    return 1;
}

static int kj_field(T *t, int obj, JSAtom atom, int *out);

/* The value of the field atom of object obj: a number is a copy of its register, so a later write to the field leaves
   it alone. */
static int kj_read(T *t, int obj, JSAtom atom, sv *out)
{
    int i;
    if (kj_field(t, obj, atom, &i))
        return -1;
    kfield *fd = &t->fields[i];
    if (fd->kind == V_FUNC) {
        *out = (sv){.k = V_FUNC, .r = fd->r, .obj = JS_VALUE_GET_OBJ(*t->cells[fd->r])};
        return 0;
    }
    if (fd->kind != V_NUM) {
        *out = (sv){.k = fd->kind, .r = fd->r};
        return 0;
    }
    *out = kj_num(kj_reg(t));
    out->isbool = fd->isbool;
    kj_emit(t, kj_op(IR_MOV, out->r, fd->r, 0));
    return 0;
}

/* The object of o: two sources of one object are one object, whose fields they share (the entry checks that they still
   are). A plain object with a hashed shape: QuickJS clones such a shape before a change once the code holds it, so the
   held shape fixes the slot and the flags of each field. Returns -1 when o is outside the subset. */
static int kj_object(T *t, JSObject *o)
{
    for (int i = 0; i < t->nobjs; i++)
        if (t->objs[i] == o)
            return i;
    if (o->class_id != JS_CLASS_OBJECT || !o->shape->is_hashed) {
        t->kinds = 1;
        if (o->class_id != JS_CLASS_OBJECT)
            return kj_fail(t, "%s where an object was expected", kj_kind(JS_MKPTR(JS_TAG_OBJECT, o)));
        return kj_fail(t, "an object whose shape is its own, after a delete or a change of the flags of a property");
    }
    if (t->nobjs == KJ_MAX_OBJS)
        return kj_fail(t, "too many objects");
    t->objs[t->nobjs] = o;
    return t->nobjs++;
}

/* The field atom of object obj, as *out: a number or boolean in a register, an array, or an object. Only an own plain
   property: a read through the prototype chain or a getter stays in the interpreter. */
static int kj_field(T *t, int obj, JSAtom atom, int *out)
{
    JSObject *o = t->objs[obj];
    JSProperty *pr;
    JSShapeProperty *prs = find_own_property(&pr, o, atom);
    if (!prs || (prs->flags & JS_PROP_TMASK) != JS_PROP_NORMAL)
        return kj_fail(t, "a field that is not an own plain property");
    uint32_t slot = (uint32_t)(pr - o->prop);
    for (int i = 0; i < t->nfields; i++)
        if (t->fields[i].obj == obj && t->fields[i].slot == slot) {
            *out = i;
            return 0;
        }
    if (t->nfields == KJ_MAX_FIELDS)
        return kj_fail(t, "too many fields");
    kfield f = {.obj = (uint16_t)obj, .slot = slot};
    JSValue v = pr->u.value;
    JSObject *p = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
    if (p && p->class_id == JS_CLASS_BYTECODE_FUNCTION) {
        /* a function, inlined at its calls: a capture whose variable is the field, after the field in the order */
        if (t->ncaps == KJ_MAX_CAPS)
            return kj_fail(t, "too many captured variables");
        f.kind = V_FUNC;
        f.r = (uint16_t)t->ncaps;
        t->order[t->norder++] = (uint16_t)(KJ_FIELD_BIT | t->nfields);
        t->fields[t->nfields] = f;
        *out = t->nfields++;
        t->cells[t->ncaps] = &pr->u.value;
        t->order[t->norder++] = (uint16_t)t->ncaps;
        t->caps[t->ncaps++] = (kcap){.src = KC_FIELD, .idx = (uint16_t)*out, .kind = V_FUNC, .same = -1,
                                     .b = p->u.func.function_bytecode};
        return 0;
    }
    sv in;
    int got = kj_input(t, v, &in);
    if (got < 0)
        return -1;
    if (!got) {
        t->kinds = 1;
        return kj_fail(t, "a field holds %s", kj_kind(v));
    }
    f.kind = in.k;
    f.isbool = in.isbool;
    f.r = in.r;
    t->order[t->norder++] = (uint16_t)(KJ_FIELD_BIT | t->nfields);
    t->fields[t->nfields] = f;
    *out = t->nfields++;
    return 0;
}

/* The capture of variable idx of source src (a kcap), whose value is in cell now, read at each entry: the same variable
   gives the same capture, also through the var_refs of two closures. Returns it, or -1. */
static int kj_capture(T *t, int src, int idx, JSValue *cell)
{
    JSValue v = *cell;
    int i = 0;
    while (i < t->ncaps && !(t->caps[i].src == src && t->caps[i].idx == idx))
        i++;
    if (i == t->ncaps) {
        if (t->ncaps == KJ_MAX_CAPS)
            return kj_fail(t, "too many captured variables");
        kcap c = {.src = src, .idx = (uint16_t)idx, .same = -1};
        for (int j = 0; j < t->ncaps && c.same < 0; j++)
            if (t->cells[j] == cell && (t->caps[j].kind == V_NUM || t->caps[j].kind == V_ARR))
                c.same = (int16_t)(t->caps[j].same < 0 ? j : t->caps[j].same);
        t->cells[t->ncaps] = cell;
        JSObject *p = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
        sv in;
        int got = 0;
        if (c.same >= 0) {
            c.kind = t->caps[c.same].kind;
            c.isbool = t->caps[c.same].isbool;
            c.r = t->caps[c.same].r;
        } else if (p && p->class_id == JS_CLASS_BYTECODE_FUNCTION) {
            c.kind = V_FUNC;
            c.b = p->u.func.function_bytecode;
        } else if ((got = kj_input(t, v, &in)) > 0) {
            c.kind = in.k;
            c.isbool = in.isbool;
            c.r = in.r;
        } else if (got < 0) {
            return -1;
        } else {
            t->kinds = 1;
            return kj_fail(t, "a captured variable is %s", kj_kind(v));
        }
        t->order[t->norder++] = (uint16_t)t->ncaps;
        t->caps[t->ncaps++] = c;
    }
    return t->caps[i].same < 0 ? i : t->caps[i].same;
}

/* The own data property obj[atom], or NULL. A lazy (autoinit) property is created first: that runs no JS. */
static JSShapeProperty *kj_own(T *t, JSObject *obj, JSAtom atom, JSProperty **pr)
{
    JSShapeProperty *prs = find_own_property(pr, obj, atom);
    if (prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_AUTOINIT) {
        JSValue v = JS_GetProperty(t->ctx, JS_MKPTR(JS_TAG_OBJECT, obj), atom);
        if (JS_IsException(v)) {
            JS_FreeValue(t->ctx, JS_GetException(t->ctx));
            return NULL;
        }
        JS_FreeValue(t->ctx, v);
        prs = find_own_property(pr, obj, atom);
    }
    return prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_NORMAL ? prs : NULL;
}

/* A guard on obj[atom]: it holds `expect`, or with expect NULL, obj has no such own property. */
static int kj_guard(T *t, JSObject *obj, JSAtom atom, JSObject *expect)
{
    for (int i = 0; i < t->nprops; i++)
        if (t->props[i].obj == obj && t->props[i].atom == atom)
            return 0;
    if (t->nprops == KJ_MAX_PROPS)
        return kj_fail(t, "too many guarded properties (Math functions, charCodeAt)");
    t->props[t->nprops++] = (kprop){obj, atom, expect};
    return 0;
}

/* A guard that obj has no own property atom: a global let or const Math would hide the Math of the global object. */
static int kj_absent(T *t, JSObject *obj, JSAtom atom)
{
    if (find_own_property1(obj, atom))
        return kj_fail(t, "a global let or const that hides Math");
    return kj_guard(t, obj, atom, NULL);
}

/* A guard on obj[atom] holding the object that it holds now. */
static int kj_prop(T *t, JSObject *obj, JSAtom atom, JSObject **out)
{
    JSProperty *pr;
    if (!kj_own(t, obj, atom, &pr) || JS_VALUE_GET_TAG(pr->u.value) != JS_TAG_OBJECT)
        return kj_fail(t, "a guarded property (Math, a Math function, charCodeAt) that is not a plain one holding an object");
    *out = JS_VALUE_GET_OBJ(pr->u.value);
    return kj_guard(t, obj, atom, *out);
}

/* The property atom of a, from its own properties up its prototype chain, with no lookup that could run JS: NULL when
   it is missing or an object on the way has exotic lookups (a proxy; fast arrays are exotic only for elements). */
static JSShapeProperty *kj_lookup(JSObject *a, JSAtom atom, JSProperty **pr)
{
    for (JSObject *o = a; o; o = o->shape->proto) {
        if (o->is_exotic && !o->fast_array)
            return NULL;
        JSShapeProperty *prs = find_own_property(pr, o, atom);
        if (prs)
            return prs;
    }
    return NULL;
}

/* The C function that a[atom] holds as a data property (kj_lookup), or NULL. Runs no JS. */
static JSObject *kj_native(JSObject *a, JSAtom atom)
{
    JSProperty *pr;
    JSShapeProperty *prs = kj_lookup(a, atom, &pr);
    JSObject *f = prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_NORMAL && JS_VALUE_GET_TAG(pr->u.value) == JS_TAG_OBJECT
                      ? JS_VALUE_GET_OBJ(pr->u.value)
                      : NULL;
    return f && f->class_id == JS_CLASS_C_FUNCTION ? f : NULL;
}

/* a.fill is the fill of typed arrays, and calling it does not throw. Runs no JS. */
static int kj_fill_ok(JSObject *a, JSAtom fill)
{
    JSObject *f = typed_array_is_oob(a) ? NULL : kj_native(a, fill);
    return f && f->u.cfunc.c_function.generic == js_typed_array_fill;
}

/* a.length is the count of its elements: the own length of a plain array, or the native getter of typed arrays (which
   gives the count, out of bounds too). Runs no JS. */
static int kj_length_ok(JSObject *a)
{
    if (a->class_id == JS_CLASS_ARRAY) {
        /* `a.length = n` past the elements keeps a fast array */
        JSValue len = a->prop[0].u.value;
        return JS_VALUE_GET_TAG(len) == JS_TAG_INT && (uint32_t)JS_VALUE_GET_INT(len) == a->u.array.count;
    }
    JSProperty *pr;
    JSShapeProperty *prs = kj_lookup(a, JS_ATOM_length, &pr);
    JSObject *g = prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_GETSET ? pr->u.getset.getter : NULL;
    return g && g->class_id == JS_CLASS_C_FUNCTION && g->u.cfunc.c_function.getter == js_typed_array_get_length;
}

/* The own data property obj[atom] holding an object: it, or NULL. Runs no JS. */
static JSObject *kj_own_object(JSObject *obj, JSAtom atom)
{
    JSProperty *pr;
    JSShapeProperty *prs = find_own_property(&pr, obj, atom);
    return prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_NORMAL && JS_VALUE_GET_TAG(pr->u.value) == JS_TAG_OBJECT
               ? JS_VALUE_GET_OBJ(pr->u.value)
               : NULL;
}

/* Destructuring an array of the realm runs no JS: Array.prototype[Symbol.iterator] and %ArrayIteratorPrototype%.next
   are the built-in ones, and no object on the prototype chain of an array iterator has the `return` that closing it
   would call (the checks of JavaScriptCore's array iterator watchpoint and SpiderMonkey's fuses). Runs no JS. */
static int kj_iter_ok(JSContext *ctx)
{
    JSObject *values = kj_own_object(JS_VALUE_GET_OBJ(ctx->class_proto[JS_CLASS_ARRAY]), JS_ATOM_Symbol_iterator);
    JSObject *iter = JS_VALUE_GET_OBJ(ctx->class_proto[JS_CLASS_ARRAY_ITERATOR]);
    JSObject *next = kj_own_object(iter, JS_ATOM_next);
    if (!values || values != JS_VALUE_GET_OBJ(ctx->array_proto_values) || !next ||
        next->class_id != JS_CLASS_C_FUNCTION || next->u.cfunc.c_function.iterator_next != js_array_iterator_next)
        return 0;
    for (JSObject *o = iter; o; o = o->shape->proto)
        if (o->is_exotic || find_own_property1(o, JS_ATOM_return))
            return 0;
    return 1;
}

/* An array whose iterator is the one of Array.prototype: a plain array of the realm with no own Symbol.iterator (the
   per-array checks of JavaScriptCore and SpiderMonkey). Runs no JS. */
static int kj_array_iter_ok(JSContext *ctx, JSObject *a)
{
    return a->shape->proto == JS_VALUE_GET_OBJ(ctx->class_proto[JS_CLASS_ARRAY]) &&
           !find_own_property1(a, JS_ATOM_Symbol_iterator);
}

/* a.entries is the built-in one, and a for-of loop over the iterator it makes runs no JS: the Symbol.iterator of the
   iterator is the built-in one of %IteratorPrototype%, which returns the iterator (kj_iter_ok checks its next). Runs
   no JS. */
static int kj_entries_ok(JSContext *ctx, JSObject *a, JSAtom entries)
{
    JSObject *f = kj_native(a, entries);
    if (!f || f->u.cfunc.c_function.generic_magic != js_create_array_iterator ||
        f->u.cfunc.magic != JS_ITERATOR_KIND_KEY_AND_VALUE)
        return 0;
    f = kj_native(JS_VALUE_GET_OBJ(ctx->class_proto[JS_CLASS_ARRAY_ITERATOR]), JS_ATOM_Symbol_iterator);
    return f && f->u.cfunc.c_function.generic == js_iterator_proto_iterator;
}

/* d = a <cond> b, as 0 or 1. */
static void kj_bool(T *t, sv c, uint16_t d)
{
    uint16_t zero = kj_const(t, c.neg), one = kj_const(t, !c.neg);
    kj_emit(t, kj_op(IR_MOV, d, zero, 0));
    irop o = kj_op(IR_JNOT, 0, c.ca, c.cb);
    o.c = c.cond;
    o.t = (uint32_t)t->nops + 2;
    kj_emit(t, o);
    kj_emit(t, kj_op(IR_MOV, d, one, 0));
}

/* A boolean that the translation knows: its branches fold. */
static sv kj_known(T *t, int value)
{
    sv v = kj_num(kj_const(t, value != 0));
    v.isbool = 1;
    v.known = 1;
    v.kval = (uint8_t)(value != 0);
    return v;
}

/* String s is true: its length is not 0. */
static sv kj_nonempty(T *t, int s)
{
    uint16_t d = kj_reg(t);
    irop o = kj_op(IR_LEN, d, 0, 0);
    o.c = (uint16_t)s;
    kj_emit(t, o);
    return (sv){.k = V_CMP, .ca = d, .cb = kj_const(t, 0), .cond = IRC_NE};
}

/* v as a value: a comparison becomes the boolean it gives. */
static sv kj_value(T *t, sv v)
{
    if (v.k != V_CMP)
        return v;
    sv b = kj_num(kj_reg(t));
    kj_bool(t, v, b.r);
    b.isbool = 1;
    return b;
}

/* Whether v is true as a condition: 1 or 0 when the translation knows it, -1 when the code must test it (a number
   that it does not know, a comparison, a string), or when v is no value of the language (an iterator step). An
   object, an array, and a function that a guard checks are true; undefined and null are false. The global Math has no
   guard until a property of it is read: a program may set it to 0. */
static int kj_truthy(sv v)
{
    switch (v.k) {
    case V_NUM: return v.known ? v.kval : -1;
    case V_UNDEF: case V_NULL: return 0;
    case V_OBJ: case V_ARR: case V_REC: case V_LIT: case V_FUNC: case V_MATHFN: case V_FILL: case V_CHARAT:
    case V_ENTRIES: case V_CLOS:
        return 1;
    default: return -1;
    }
}

/* Whether variable i of f holds a number or undefined (kwide): a local of a function, not of the frame of a loop. */
static int kj_wide(T *t, F *f, int i)
{
    for (int w = 0; !f->region && i >= f->nargs && w < t->wide.n; w++)
        if (t->wide.b[w] == f->b && t->wide.local[w] == i - f->nargs)
            return 1;
    return 0;
}

/* Variable i of f has values of two kinds on the paths into a loop head or a read: the translation runs again with it
   as a number or undefined (kwide), when it is a local. A kind other than those fails there again. */
static void kj_widen(T *t, F *f, int i)
{
    if (f->region || i < f->nargs || kj_wide(t, f, i) || t->wide.n == KJ_MAX_WIDE)
        return;
    t->wide.b[t->wide.n] = f->b;
    t->wide.local[t->wide.n++] = (uint16_t)(i - f->nargs);
    t->wide.again = 1;
}

/* Before a write to register r: the stack values that read r get a copy, so they keep the old value. */
static void kj_unalias(T *t, sv *st, int n, uint16_t r)
{
    int copy = -1;
    for (int i = 0; i < n; i++) {
        sv *v = &st[i];
        int num = v->k == V_NUM && v->r == r, cmp = v->k == V_CMP && (v->ca == r || v->cb == r);
        int flag = v->k == V_NUM && v->orundef && v->ur == r;
        if (!num && !cmp && !flag)
            continue;
        if (copy < 0) {
            copy = kj_reg(t);
            kj_emit(t, kj_op(IR_MOV, (uint16_t)copy, r, 0));
        }
        if (flag)
            v->ur = (uint16_t)copy;
        if (num)
            v->r = (uint16_t)copy;
        if (cmp && v->ca == r)
            v->ca = (uint16_t)copy;
        if (cmp && v->cb == r)
            v->cb = (uint16_t)copy;
    }
}

/* v written to register r of a local or a parameter: the stack values that read r keep the old value. */
static sv kj_assign(T *t, sv *st, int n, uint16_t r, sv v)
{
    kj_unalias(t, st, n, r);
    if (v.r != r)
        kj_emit(t, kj_op(IR_MOV, r, v.r, 0));
    v.r = r;
    return v;
}

/* A value that a literal can hold: one that the interpreter can take, or another literal. */
static int kj_held(sv v)
{
    return v.k != V_NONE && v.k != V_FILL && v.k != V_MATH && v.k != V_MATHFN && v.k != V_CHARAT && v.k != V_ITER &&
           v.k != V_NEXT && v.k != V_CATCH && v.k != V_CMP && v.k != V_ENTRIES && v.k != V_CLOS;
}

/* v as a literal holds it: a number in a register of its own, so a later write to the variable that gave it leaves the
   literal alone. */
static sv kj_own_reg(T *t, sv v)
{
    if (v.k == V_NUM) {
        uint16_t r = kj_reg(t);
        kj_emit(t, kj_op(IR_MOV, r, v.r, 0));
        v.r = r;
        v.known = 0;
    }
    return v;
}

/* Whether literal l holds a value that names array slot s, also through a literal that it holds. */
static int kj_lit_names(T *t, int l, int s)
{
    for (int i = 0; i < t->lits[l].n; i++) {
        sv v = t->lits[l].vals[i];
        if (((v.k == V_ARR || v.k == V_REC) && v.r == s) || (v.k == V_LIT && kj_lit_names(t, v.r, s)))
            return 1;
    }
    return 0;
}

/* The renames of kj_unalias_slot: the slot that takes the array of s, and the copy of each literal. */
typedef struct {
    int s, tmp;
    int lit[KJ_MAX_LITS]; /* the copy of literal i, or -1 */
} krename;

/* v names slot tmp instead of s, or a copy of the literal that names s: a literal never changes, as the paths that the
   translation has not reached yet may hold it too. */
static int kj_rename(T *t, krename *m, sv *v)
{
    if ((v->k == V_ARR || v->k == V_FILL || v->k == V_ENTRIES || v->k == V_REC || (v->k == V_ITER && (v->cb == 1 || v->cb == 2))) &&
        v->r == m->s) {
        if (m->tmp < 0) {
            if (t->narr == KJ_MAX_ARRAYS)
                return kj_fail(t, "too many arrays");
            m->tmp = t->narr++;
            t->arrobj[m->tmp] = t->arrobj[m->s];
            t->arr_type[m->tmp] = t->arr_type[m->s];
            t->k.arr_cls[m->tmp] = t->k.arr_cls[m->s];
            t->k.recs[m->tmp] = t->k.recs[m->s];
            t->k.temps |= (uint64_t)1 << m->tmp;
            irop o = kj_op(IR_ASET, 0, (uint16_t)m->s, 0);
            o.c = (uint16_t)m->tmp;
            kj_emit(t, o);
        }
        v->r = (uint16_t)m->tmp;
    } else if ((v->k == V_LIT || (v->k == V_ITER && (v->cb == 0 || v->cb == 3))) && kj_lit_names(t, v->r, m->s)) {
        int l = v->r;
        if (m->lit[l] < 0) {
            if (t->nlits == KJ_MAX_LITS)
                return kj_fail(t, "too many literals");
            int c = m->lit[l] = t->nlits++;
            t->lits[c] = t->lits[l];
            for (int i = 0; i < t->lits[c].n; i++)
                if (kj_rename(t, m, &t->lits[c].vals[i]))
                    return -1;
        }
        v->r = (uint16_t)m->lit[l];
    }
    return 0;
}

/* Whether op pos of f is in a loop of f. */
static int kj_in_loop(F *f, int pos)
{
    for (int head = 0; head <= pos; head++)
        if (f->head[head] && f->loop_start[head] <= pos && f->loop_end[head] >= pos)
            return 1;
    return 0;
}

/* Before a write of another array to array slot s at op pos of f: each value of this path that names s (on the stacks
   and in the variables of the frames, also in a literal) names a new slot instead, which takes the array of s now, so
   the value keeps it. The copy runs at each run of the write: a value of a caller, which a loop of an inlined function
   does not make again, would take the array of a later iteration. */
static int kj_unalias_slot(T *t, F *f, int pos, sv *st, int sp, int s)
{
    krename m = {.s = s, .tmp = -1};
    memset(m.lit, -1, sizeof m.lit);
    int loop = 0;
    for (F *g = f; g; g = g->up) {
        sv *lists[2] = {g == f ? st : (sv *)g->cst, g->var};
        int lens[2] = {g == f ? sp : g->csp, g->nvars};
        for (int l = 0; l < 2; l++)
            for (int i = 0; i < lens[l]; i++) {
                uint16_t was = lists[l][i].r;
                if (kj_rename(t, &m, &lists[l][i]))
                    return -1;
                if (loop && lists[l][i].r != was)
                    return kj_fail(t, "a write of an array in a loop of an inlined function, while its caller holds "
                                      "the old one");
            }
        loop |= kj_in_loop(g, g == f ? pos : g->cpc);
    }
    return 0;
}

/* A variable at a join: the same value on both paths stays, a number or a boolean in its register stays known only
   when both paths know the same value, and anything else is no value. */
static void kj_meet(sv *s, const sv *v)
{
    if (s->k == V_NUM && v->k == V_NUM && s->r == v->r && s->isbool == v->isbool && s->orundef == v->orundef &&
        s->ur == v->ur)
        s->known = s->known && v->known && s->kval == v->kval;
    else if (s->k != v->k || s->r != v->r || s->obj != v->obj || s->none != v->none || s->k == V_NUM ||
             (s->k == V_CMP && (s->ca != v->ca || s->cb != v->cb || s->cond != v->cond || s->neg != v->neg)))
        *s = (sv){.k = V_NONE, .none = s->k == V_NONE && v->k == V_NONE && s->none == v->none ? s->none : NONE_UNKNOWN};
}

/* How kj_access finds that an op touches a variable. */
enum { KA_READ = 1, KA_WRITE = 2 };

static int kj_access(const uint8_t *code, int pos, int nargs, int *v);
static int kj_captured(JSFunctionBytecode *b, int nargs, int i);

/* The variables with no value that the loop at head writes become unknown in vars. */
static void kj_loop_writes(F *f, int head, sv *vars)
{
    const uint8_t *code = f->b->byte_code_buf;
    for (int pos = f->loop_start[head]; pos <= f->loop_end[head]; pos += short_opcode_info(code[pos]).size) {
        int i;
        if ((kj_access(code, pos, f->nargs, &i) & KA_WRITE) && i < f->nvars && vars[i].k == V_NONE)
            vars[i].none = NONE_UNKNOWN;
    }
}

/* Control flows to pos with the stack st[0..n) and the variables of f. The first path in fixes the registers of the
   stack there, and a later one moves its values into them; the variables meet. A loop head knows no value, since a
   later iteration may change it, and a jump back to it must give each variable as the head took it. */
static int kj_flow(T *t, F *f, int pos, sv *st, int n)
{
    kstate *s = f->snap[pos];
    int back = f->posmap[pos] >= 0;
    if (back) {
        if (!s || s->n != n)
            return kj_fail(t, "a backward jump with another stack, at %d", pos);
        for (int i = 0; i < f->nvars; i++) {
            sv head = s->v[s->n + i], here = f->var[i];
            kj_meet(&head, &here);
            /* a variable with no value that the loop writes is unknown at the head already (kj_loop_writes) */
            if (head.k != s->v[s->n + i].k || head.none != s->v[s->n + i].none) {
                /* undefined at the head and a number at the jump back, or the other way: a number or undefined in
                   the translation that comes next */
                sv a = s->v[s->n + i], c = f->var[i];
                if ((a.k == V_UNDEF && (c.k == V_NUM || c.k == V_NONE)) || (c.k == V_UNDEF && a.k == V_NUM))
                    kj_widen(t, f, i);
                return kj_fail(t, "a loop that changes the kind of a variable, at %d", pos);
            }
        }
    }
    int first = !s;
    if (first) {
        s = f->snap[pos] = ir_must(malloc(sizeof *s + (n + f->nvars) * sizeof(sv)));
        s->n = n;
        memcpy(s->v + n, f->var, f->nvars * sizeof(sv));
        for (int i = 0; f->head[pos] && i < f->nvars; i++)
            s->v[n + i].known = 0;
        /* a closure called in the loop may write a captured variable of a caller */
        for (F *g = f->up; f->head[pos] && g; g = g->up)
            for (int i = 0; i < g->nvars; i++)
                if (kj_captured(g->b, g->nargs, i))
                    g->var[i].known = 0;
        /* a variable with no value at a loop head holds, after the first iteration, what the loop wrote to it */
        if (f->head[pos])
            kj_loop_writes(f, pos, s->v + n);
    } else if (s->n != n) {
        return kj_fail(t, "stack depth differs at %d", pos);
    } else if (!back) {
        for (int i = 0; i < f->nvars; i++)
            kj_meet(&s->v[n + i], &f->var[i]);
    }
    for (int i = 0; i < n; i++) {
        sv v = st[i], *want = &s->v[i];
        /* its flag would not go with it: a test for undefined after the join would find a number */
        if (v.k == V_NUM && v.orundef)
            return kj_fail(t, "a number or undefined that meets another value at %d", pos);
        if (v.k == V_NUM || v.k == V_CMP) {
            /* A comparison that meets another value becomes a boolean in a register. */
            int isbool = v.k == V_CMP || v.isbool;
            if (first)
                *want = (sv){.k = V_NUM, .r = kj_reg(t), .isbool = (uint8_t)isbool};
            else if (want->k != V_NUM || want->isbool != isbool)
                return kj_fail(t, "a boolean and a number meet at %d", pos);
            if (v.k == V_CMP)
                kj_bool(t, v, want->r);
            else if (want->r != v.r)
                kj_emit(t, kj_op(IR_MOV, want->r, v.r, 0));
        } else if (first) {
            *want = v;
        } else if (want->k != v.k || want->r != v.r || want->obj != v.obj || (v.k == V_ITER && (want->ca != v.ca || want->cb != v.cb || want->pairs != v.pairs))) {
            return kj_fail(t, "two different values meet at %d", pos);
        }
    }
    return 0;
}

static void kj_jump(T *t, F *f, irop o, int pos)
{
    if (f->posmap[pos] >= 0) {
        o.t = (uint32_t)f->posmap[pos];
        kj_emit(t, o);
        return;
    }
    int at = kj_emit(t, o);
    f->patches = ir_must(realloc(f->patches, (f->npatches + 1) * sizeof(patch)));
    f->patches[f->npatches++] = (patch){at, pos};
}

/* Whether op pos of f is outside the loop that the code runs: the interpreter goes on there. */
static int kj_outside(const F *f, int pos)
{
    return f->region && (pos < f->lo || pos > f->hi);
}

static int kj_exit(T *t, F *f, const sv *st, int sp, int pos, const char *why);

/* The loop ends: the code leaves for the interpreter at op pos of f, with the stack st[0..n). */
static void kj_loop_end(T *t, F *f, const sv *st, int n, int pos)
{
    irop o = kj_op(IR_LEAVE, 0, 0, 0);
    o.t = (uint32_t)kj_exit(t, f, st, n, pos, NULL);
    /* the usual way out of the code of a loop, which the log does not tell */
    if (o.t)
        t->exits[o.t].taken = 1;
    kj_emit(t, o);
}

/* A jump from op pos of f to op target, with the stack st[0..n): out of the loop that the code runs, it leaves. The
   path ends there. A jump back to code that no path reached yet (the pattern of a destructuring before its
   initializer) sets *next to it: the translation goes on there, so the code after it joins the paths around it.
   Returns -1 when the translation stops. */
static int kj_goto(T *t, F *f, int pos, int target, sv *st, int n, int *next)
{
    if (kj_outside(f, target)) {
        kj_loop_end(t, f, st, n, target);
        return 0;
    }
    if (kj_flow(t, f, target, st, n))
        return -1;
    kj_jump(t, f, kj_op(IR_JMP, 0, 0, 0), target);
    if (target < pos && f->posmap[target] < 0)
        *next = target;
    return 0;
}

/* A conditional jump. The moves into the registers of the target run on both branches, which is harmless: every
   path into the target writes them again. */
static int kj_cond(T *t, F *f, int when_false, sv c, int pos, sv *st, int n)
{
    irop o;
    if (c.k == V_CMP) {
        o = kj_op(IR_JNOT, 0, c.ca, c.cb);
        o.c = c.cond;
        when_false ^= c.neg;
    } else if (c.k == V_NUM) {
        o = kj_op(IR_JFALSE, 0, c.r, 0);
    } else {
        return kj_fail(t, "a condition that is not a number, at %d", pos);
    }
    if (kj_outside(f, pos)) {
        /* a jump out of the loop: the branch that takes it leaves */
        int at = kj_emit(t, o);
        if (when_false) {
            int skip = kj_emit(t, kj_op(IR_JMP, 0, 0, 0));
            t->ops[at].t = (uint32_t)t->nops;
            kj_loop_end(t, f, st, n, pos);
            t->ops[skip].t = (uint32_t)t->nops;
        } else {
            kj_loop_end(t, f, st, n, pos);
            t->ops[at].t = (uint32_t)t->nops;
        }
        t->nconds++;
        return 0;
    }
    if (kj_flow(t, f, pos, st, n))
        return -1;
    if (when_false) {
        kj_jump(t, f, o, pos);
    } else {
        int skip = kj_emit(t, o);
        kj_jump(t, f, kj_op(IR_JMP, 0, 0, 0), pos);
        t->ops[skip].t = (uint32_t)t->nops;
    }
    t->nconds++;
    return 0;
}

static void kj_fill_f32(const irarr *a, double v)
{
    float x = (float)v;
    for (size_t i = 0; i < a->len; i++)
        a->ptr[i] = x;
}

/* ToUint32 of v, as JS_ToUint32 gives it to fill. */
static uint32_t kj_uint32(double v)
{
    if (!isfinite(v))
        return 0;
    double m = fmod(trunc(v), 4294967296.0);
    if (m < 0)
        m += 4294967296.0;
    return (uint32_t)m;
}

static void kj_fill_i32(const irarr *a, double v)
{
    uint32_t x = kj_uint32(v);
    for (size_t i = 0; i < a->len; i++)
        ((uint32_t *)a->ptr)[i] = x;
}

static void kj_fill_i16(const irarr *a, double v)
{
    uint16_t x = (uint16_t)kj_uint32(v);
    for (size_t i = 0; i < a->len; i++)
        ((uint16_t *)a->ptr)[i] = x;
}

static void kj_fill_i8(const irarr *a, double v)
{
    memset(a->ptr, (uint8_t)kj_uint32(v), a->len);
}

/* ToUint8Clamp, as JS_ToUint8ClampFree: NaN and below 0 give 0, above 255 gives 255, else the nearest, ties to even */
static void kj_fill_u8c(const irarr *a, double v)
{
    memset(a->ptr, isnan(v) || v < 0 ? 0 : v > 255 ? 255 : (int)lrint(v), a->len);
}

static void kj_fill_f64(const irarr *a, double v)
{
    for (size_t i = 0; i < a->len; i++)
        ((double *)a->ptr)[i] = v;
}

/* A Math method call, by the C function that Math holds, not by its name. */
static int kj_math(T *t, JSObject *fobj, sv *a, int n, sv *out)
{
    if (fobj->class_id != JS_CLASS_C_FUNCTION)
        return kj_fail(t, "a Math method that is not a C function");
    for (int i = 0; i < n; i++)
        if (a[i].k != V_NUM)
            return kj_fail(t, "a Math argument that is not a number");
    JSCFunctionType cf = fobj->u.cfunc.c_function;
    int proto = fobj->u.cfunc.cproto;
    uint16_t d;
    if (cf.generic_magic == js_math_min_max) {
        int is_max = fobj->u.cfunc.magic;
        d = n ? a[0].r : kj_const(t, is_max ? -INFINITY : INFINITY);
        for (int i = 1; i < n; i++) {
            uint16_t r = kj_reg(t);
            kj_emit(t, kj_op(is_max ? IR_MAX : IR_MIN, r, d, a[i].r));
            d = r;
        }
    } else if (cf.generic == js_math_imul && n == 2) {
        d = kj_reg(t);
        kj_emit(t, kj_op(IR_IMUL, d, a[0].r, a[1].r));
    } else if (cf.generic == js_math_hypot && n >= 2) {
        d = a[0].r;
        for (int i = 1; i < n; i++) {
            uint16_t r = kj_reg(t);
            irop o = kj_op(IR_CALL2, r, d, a[i].r);
            o.fn = (void *)hypot;
            kj_emit(t, o);
            d = r;
        }
    } else if (proto == JS_CFUNC_f_f && n == 1) {
        d = kj_reg(t);
        irop o = kj_op(cf.f_f == js_math_fabs ? IR_ABS : IR_CALL1, d, a[0].r, 0);
        o.fn = (void *)cf.f_f;
        kj_emit(t, o);
    } else if (proto == JS_CFUNC_f_f_f && n == 2) {
        d = kj_reg(t);
        irop o = kj_op(IR_CALL2, d, a[0].r, a[1].r);
        o.fn = (void *)cf.f_f_f;
        kj_emit(t, o);
    } else {
        return kj_fail(t, "a Math method with %d arguments outside the subset", n);
    }
    *out = kj_num(d);
    return 0;
}

/* The target of the jump at pos, or -1 when it is not a jump. */
static int kj_target(const uint8_t *code, int pos)
{
    const uint8_t *a = code + pos + 1;
    switch (code[pos]) {
    case OP_if_false: case OP_if_true: case OP_goto: return pos + 1 + (int32_t)get_u32(a);
    case OP_goto16: return pos + 1 + (int16_t)get_u16(a);
    case OP_if_false8: case OP_if_true8: case OP_goto8: return pos + 1 + (int8_t)a[0];
    default: return -1;
    }
}

/* The local of an op of the formats loc, loc8, and none_loc: get_loc0_loc1 reads locals 0 and 1, and gives 0. */
static int kj_loc(int op, const uint8_t *arg)
{
    if (op >= OP_get_loc0 && op <= OP_get_loc3)
        return op - OP_get_loc0;
    if (op >= OP_put_loc0 && op <= OP_put_loc3)
        return op - OP_put_loc0;
    if (op >= OP_set_loc0 && op <= OP_set_loc3)
        return op - OP_set_loc0;
    if (op == OP_get_loc0_loc1)
        return 0;
    return short_opcode_info(op).fmt == OP_FMT_loc8 ? arg[0] : get_u16(arg);
}

/* The parameter of get_arg, put_arg, set_arg, and their short forms, or -1 for another opcode. */
static int kj_arg(int op, const uint8_t *arg)
{
    if (op >= OP_get_arg0 && op <= OP_get_arg3)
        return op - OP_get_arg0;
    if (op >= OP_put_arg0 && op <= OP_put_arg3)
        return op - OP_put_arg0;
    if (op >= OP_set_arg0 && op <= OP_set_arg3)
        return op - OP_set_arg0;
    return op == OP_get_arg || op == OP_put_arg || op == OP_set_arg ? get_u16(arg) : -1;
}

/* The variable that a get, put, or set of a parameter or a local reads or writes, or -1 past the parameters. */
static int kj_var(F *f, int op, const uint8_t *arg)
{
    int a = kj_arg(op, arg);
    if (a >= 0)
        return a < f->nargs ? a : -1;
    return f->nargs + kj_loc(op, arg);
}

/* The variable of a frame with nargs parameters (the parameters, then the locals) that the op at pos touches, in *v:
   KA_READ, KA_WRITE, or both, as inc_loc and the put_loc_checks read before they write; 0 for an op that touches none.
   get_loc0_loc1 reads locals 0 and 1, and *v is local 0. */
static int kj_access(const uint8_t *code, int pos, int nargs, int *v)
{
    int op = code[pos], fmt = short_opcode_info(op).fmt;
    const uint8_t *arg = code + pos + 1;
    if (fmt == OP_FMT_arg || fmt == OP_FMT_none_arg) {
        *v = kj_arg(op, arg);
        return op == OP_get_arg || (op >= OP_get_arg0 && op <= OP_get_arg3) ? KA_READ : KA_WRITE;
    }
    if (fmt != OP_FMT_loc && fmt != OP_FMT_loc8 && fmt != OP_FMT_none_loc)
        return 0;
    *v = nargs + kj_loc(op, arg);
    switch (op) {
    case OP_put_loc_check: case OP_put_loc_check_init: case OP_inc_loc: case OP_dec_loc: case OP_add_loc:
        return KA_READ | KA_WRITE;
    case OP_put_loc: case OP_put_loc8: case OP_put_loc0: case OP_put_loc1: case OP_put_loc2: case OP_put_loc3:
    case OP_set_loc: case OP_set_loc8: case OP_set_loc0: case OP_set_loc1: case OP_set_loc2: case OP_set_loc3:
    case OP_set_loc_uninitialized:
        return KA_WRITE;
    default:
        /* the gets, and close_loc and using_dispose, which read the variable */
        return KA_READ;
    }
}

/* The number that the push at p gives: 1 with *v set, or 0 when the opcode is not the push of a number. */
static int kj_push_value(JSFunctionBytecode *b, const uint8_t *p, double *v)
{
    const uint8_t *a = p + 1;
    switch (*p) {
    case OP_push_minus1: case OP_push_0: case OP_push_1: case OP_push_2: case OP_push_3:
    case OP_push_4: case OP_push_5: case OP_push_6: case OP_push_7:
        *v = *p - OP_push_0;
        return 1;
    case OP_push_i8: *v = (int8_t)a[0]; return 1;
    case OP_push_i16: *v = (int16_t)get_u16(a); return 1;
    case OP_push_i32: *v = (int32_t)get_u32(a); return 1;
    case OP_push_const8: case OP_push_const:
        return kj_number(b->cpool[*p == OP_push_const8 ? a[0] : get_u32(a)], v);
    default: return 0;
    }
}

/* The push of a number constant at p: 1 with *out set, or 0 when the opcode is not one. */
static int kj_push_num(T *t, JSFunctionBytecode *b, const uint8_t *p, sv *out)
{
    double v;
    if (!kj_push_value(b, p, &v))
        return 0;
    *out = kj_num(kj_const(t, v));
    return 1;
}

/* Parameter i with a number default, `p = c`: 1 with *c set when its default, `get_arg i; dup; is_undefined; if_false L;
   drop; push c; set_arg i; L:`, is the first code that reads or writes it, and no jump before skips past it. After the
   default, the parameter holds what the entry gives when it takes c for undefined. */
static int kj_default(JSFunctionBytecode *b, int i, double *c)
{
    const uint8_t *code = b->byte_code_buf;
    int at = 0;
    for (; at < b->byte_code_len && kj_arg(code[at], code + at + 1) != i; at += short_opcode_info(code[at]).size)
        if (kj_target(code, at) > at)
            return 0;
    if (at == b->byte_code_len || !(code[at] == OP_get_arg || (code[at] >= OP_get_arg0 && code[at] <= OP_get_arg3)))
        return 0;
    int p = at + short_opcode_info(code[at]).size;
    if (code[p] != OP_dup || code[p + 1] != OP_is_undefined)
        return 0;
    int jump = p + 2, end = kj_target(code, jump);
    if (code[jump] != OP_if_false && code[jump] != OP_if_false8)
        return 0;
    p = jump + short_opcode_info(code[jump]).size;
    if (code[p] != OP_drop || !kj_push_value(b, code + p + 1, c))
        return 0;
    p += 1 + short_opcode_info(code[p + 1]).size;
    int set = code[p] == OP_set_arg || (code[p] >= OP_set_arg0 && code[p] <= OP_set_arg3);
    return set && kj_arg(code[p], code + p + 1) == i && p + short_opcode_info(code[p]).size == end;
}

static int kj_translate(T *t, JSObject *fn, int clos, int src, F *up, sv *args, int argc, const sv *recv, int depth,
                        uint16_t *ret, int *ret_kind);

/* Whether op writes a variable and keeps the value on the stack: set_loc, set_arg, set_var_ref. */
static int kj_is_set(int op)
{
    return op == OP_set_loc || op == OP_set_loc8 || (op >= OP_set_loc0 && op <= OP_set_loc3) || op == OP_set_arg ||
           (op >= OP_set_arg0 && op <= OP_set_arg3) || op == OP_set_var_ref ||
           (op >= OP_set_var_ref0 && op <= OP_set_var_ref3);
}

/* Variable i of frame sf: its arguments, then its locals. */
static JSValue *kj_frame_cell(JSStackFrame *sf, int i)
{
    return i < sf->arg_count ? &sf->arg_buf[i] : &sf->var_buf[i - sf->arg_count];
}

/* Whether a closure captures variable i of b, with nargs arguments in its frame: an extra argument, which
   only `arguments` reads, is not. */
static int kj_captured(JSFunctionBytecode *b, int nargs, int i)
{
    int def = i < b->arg_count ? i : i < nargs ? -1 : b->arg_count + i - nargs;
    return def >= 0 && b->vardefs && b->vardefs[def].is_captured;
}

/* Whether no path of the bytecode of f from pc reads variable i (the parameters, then the locals) before it writes it, so that an
   exit may give it any value. A captured variable, which a closure reads, and each variable of a function with a catch,
   a finally, `arguments`, `with`, an eval, or a reference to a variable count as read. */
static int kj_dead(F *f, int pc, int i)
{
    JSFunctionBytecode *b = f->b;
    const uint8_t *code = b->byte_code_buf;
    int len = b->byte_code_len;
    if (kj_captured(b, f->nargs, i))
        return 0;
    for (int p = 0; f->opaque < 0; p += short_opcode_info(code[p]).size) {
        int op = p < len ? code[p] : -1;
        if (op == OP_catch || op == OP_gosub || op == OP_special_object || op == OP_eval || op == OP_apply_eval ||
            (op >= OP_with_get_var && op <= OP_with_get_ref_undef) || (op >= OP_make_loc_ref && op <= OP_make_var_ref_ref))
            f->opaque = 1;
        else if (op < 0)
            f->opaque = 0;
    }
    if (f->opaque)
        return 0;
    uint8_t *seen = ir_must(calloc(len + 1, 1));
    int *todo = ir_must(malloc((len + 1) * sizeof(int)));
    int n = 0, dead = 1;
    todo[n++] = pc;
    seen[pc] = 1;
    while (n && dead) {
        for (int p = todo[--n]; p < len;) {
            int op = code[p], v, use = kj_access(code, p, f->nargs, &v);
            if (use && (v == i || (op == OP_get_loc0_loc1 && v + 1 == i))) {
                dead = !(use & KA_READ);
                break;
            }
            int target = kj_target(code, p);
            if (target >= 0 && !seen[target]) {
                seen[target] = 1;
                todo[n++] = target;
            }
            if (op == OP_goto || op == OP_goto8 || op == OP_goto16 || op == OP_return || op == OP_return_undef ||
                op == OP_return_async || op == OP_throw || op == OP_throw_error || op == OP_tail_call ||
                op == OP_tail_call_method || op == OP_ret)
                break;
            p += short_opcode_info(op).size;
            if (seen[p])
                break;
            seen[p] = 1;
        }
    }
    free(seen);
    free(todo);
    return dead;
}

/* Whether the interpreter can take v at an exit, and the registers that it reads into regs[*n...] (counted only, when
   regs is NULL): a literal is made there from its values (as V8 and JavaScriptCore make an object that escape analysis
   removed, at a deoptimization). */
static int kj_exit_value(T *t, sv v, uint16_t *regs, int *n)
{
    switch (v.k) {
    case V_NONE: return v.none != NONE_UNKNOWN;
    case V_MATH: case V_MATHFN: case V_CHARAT: return v.obj != NULL;
    case V_FILL: case V_ENTRIES: return 0;
    case V_ITER:
        if (v.cb >= 2) {
            if (regs)
                regs[*n] = v.ca;
            *n += 1;
        }
        return v.cb == 1 || v.cb == 2 || (v.cb == 0 && v.ca == KJ_DONE) ||
               kj_exit_value(t, (sv){.k = V_LIT, .r = v.r}, regs, n);
    case V_NUM: case V_CMP:
        if (regs)
            regs[*n] = v.k == V_NUM ? v.r : v.ca;
        if (regs && (v.k == V_CMP || v.orundef))
            regs[*n + 1] = v.k == V_CMP ? v.cb : v.ur;
        *n += v.k == V_NUM && !v.orundef ? 1 : 2;
        return 1;
    case V_LIT: {
        int ok = 1;
        for (int i = 0; i < t->lits[v.r].n; i++)
            ok &= kj_exit_value(t, t->lits[v.r].vals[i], regs, n);
        return ok;
    }
    default: return 1;
    }
}

/* An exit at op pos of f, with the stack st[0..sp) before the op: the frames of f and of the callers that inline it.
   Returns its number, or 0 when a value cannot go to the interpreter: then the call runs again from the start. */
static int kj_exit(T *t, F *f, const sv *st, int sp, int pos, const char *why)
{
    int nlev = 0;
    for (F *g = f; g; g = g->up)
        nlev++;
    klevel *lev = ir_must(calloc(nlev, sizeof(klevel)));
    int nregs = 0, ok = 1;
    int l = nlev;
    for (F *g = f; g; g = g->up) {
        klevel *e = &lev[--l];
        const sv *stack = g == f ? st : g->cst;
        e->b = g->b;
        e->pc = g == f ? pos : g->cpc;
        e->nargs = g->nargs;
        e->nvars = g->nvars;
        e->sp = g == f ? sp : g->csp;
        e->v = ir_must(malloc((e->nvars + e->sp) * sizeof(sv) + 1));
        ok &= e->sp <= g->b->stack_size;
        memcpy(e->v, g->var, e->nvars * sizeof(sv));
        memcpy(e->v + e->nvars, stack, e->sp * sizeof(sv));
        /* a variable whose value differs between the paths here: any value, when nothing reads it from here */
        for (int i = 0; i < e->nvars; i++)
            if (e->v[i].k == V_NONE && e->v[i].none == NONE_UNKNOWN && kj_dead(g, e->pc, i))
                e->v[i] = (sv){.k = V_UNDEF};
        for (int i = 0; i < e->nvars + e->sp; i++) {
            /* a closure is made again in the frame of its maker only, whose variables it refers to */
            if (e->v[i].k == V_CLOS && t->clos[e->v[i].r].maker != g)
                ok = 0;
            ok &= kj_exit_value(t, e->v[i], NULL, &nregs);
        }
    }
    if (!ok) {
        for (int i = 0; i < nlev; i++)
            free(lev[i].v);
        free(lev);
        return 0;
    }
    uint16_t *regs = ir_must(malloc(nregs * sizeof(uint16_t) + 1));
    int n = 0;
    for (int i = 0; i < nlev; i++)
        for (int j = 0; j < lev[i].nvars + lev[i].sp; j++)
            kj_exit_value(t, lev[i].v[j], regs, &n);
    if (t->nexits == t->capexits) {
        t->capexits *= 2;
        t->exits = ir_must(realloc(t->exits, t->capexits * sizeof(kexit)));
    }
    t->exits[t->nexits] = (kexit){nlev, lev, {regs, n}, 0, why ? strdup(why) : NULL};
    return t->nexits++;
}

/* Free the exits from the n-th on. */
static void kj_free_exits(kexit *exits, int from, int n)
{
    for (int i = from; i < n; i++) {
        for (int l = 0; l < exits[i].nlev; l++)
            free(exits[i].lev[l].v);
        free(exits[i].lev);
        free(exits[i].regs.regs);
        free(exits[i].why);
    }
}

static intptr_t kj_load_array(irenv *env, intptr_t d, intptr_t s, double i);

/* A plain object whose shape fixes its fields: a hashed shape, which QuickJS clones before a change once the code holds
   it (kj_object). */
static int kj_record(JSValueConst v)
{
    JSObject *p = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
    return p && p->class_id == JS_CLASS_OBJECT && p->shape->is_hashed;
}

/* What each element of plain array a is: V_ARR, an array of the class of the first (a typed array, or a plain array in
   its fast form); V_STR, a flat string of the width of the first; V_REC, a plain object of the shape of the first; or
   V_NONE. */
static vkind kj_elements(JSObject *a)
{
    JSValue *e = a->u.array.u.values;
    uint32_t n = a->u.array.count;
    for (uint32_t i = 0; i < n; i++) {
        JSObject *p = kj_array(e[i]);
        int same = JS_VALUE_GET_TAG(e[i]) == JS_TAG_STRING && JS_VALUE_GET_TAG(e[0]) == JS_TAG_STRING
                       ? JS_VALUE_GET_STRING(e[i])->is_wide_char == JS_VALUE_GET_STRING(e[0])->is_wide_char
                   : kj_record(e[0])
                       ? kj_record(e[i]) && JS_VALUE_GET_OBJ(e[i])->shape == JS_VALUE_GET_OBJ(e[0])->shape
                       : p && kj_array(e[0]) && p->class_id == kj_array(e[0])->class_id;
        if (!same)
            return V_NONE;
    }
    return !n ? V_NONE : JS_VALUE_GET_TAG(e[0]) == JS_TAG_STRING ? V_STR : kj_record(e[0]) ? V_REC : V_ARR;
}

/* The code leaves for the interpreter at op pos of f, with the stack pre[0..presp) before it, when register r holds c. */
static void kj_leave_if(T *t, F *f, const sv *pre, int presp, int pos, uint16_t r, double c, const char *why)
{
    irop skip = kj_op(IR_JNOT, 0, r, kj_const(t, c));
    skip.c = IRC_EQ;
    skip.t = (uint32_t)t->nops + 2;
    kj_emit(t, skip);
    irop leave = kj_op(IR_LEAVE, 0, 0, 0);
    leave.t = (uint32_t)kj_exit(t, f, pre, presp, pos, why);
    kj_emit(t, leave);
}

/* Element i (a register) of the array of slot a, read at op pos of f with the stack pre[0..presp) before it, where the
   code leaves when the element is outside the subset: an array or a string, of the kind of the elements of a plain
   array of arrays, strings, or records, in a slot of its own that a guard checks as an entry checks its arrays and
   strings (V8 loads an element, then checks its map), else a number. Returns -1 when the slots ran out. */
static int kj_element(T *t, F *f, const sv *pre, int presp, int pos, int a, uint16_t i, sv *out)
{
    if (!t->elems[a])
        t->elems[a] = (uint8_t)(t->arr_type[a] == IRA_JSV ? kj_elements(t->arrobj[a]) : V_NONE) + 1;
    vkind kind = t->elems[a] - 1;
    if (kind == V_NONE) {
        *out = kj_num(kj_reg(t));
        irop o = kj_op(IR_LOADJ, out->r, i, 0);
        o.c = (uint16_t)a;
        o.t = (uint32_t)kj_exit(t, f, pre, presp, pos, "an element read that found no number");
        kj_emit(t, o);
        return 0;
    }
    JSValue first = t->arrobj[a]->u.array.u.values[0];
    int s = kind == V_STR ? kj_string_slot(t, first) : kj_slot(t, JS_VALUE_GET_OBJ(first));
    if (s < 0)
        return kj_fail(t, "too many arrays");
    if (kind == V_REC)
        t->k.recs[s] = JS_VALUE_GET_OBJ(first)->shape;
    t->k.temps |= (uint64_t)1 << s;
    uint16_t ok = kj_reg(t);
    irop o = kj_op(IR_LOADA, ok, i, (uint16_t)a);
    o.c = (uint16_t)s;
    o.fn = (void *)kj_load_array;
    kj_emit(t, o);
    kj_leave_if(t, f, pre, presp, pos, ok, 0, "an element read that found no value that the guards take");
    *out = (sv){.k = kind, .r = (uint16_t)s};
    return 0;
}

/* A new literal of the code, or -1 when there are too many. */
static int kj_lit(T *t, klit l)
{
    if (t->nlits == KJ_MAX_LITS)
        return kj_fail(t, "too many literals");
    t->lits[t->nlits] = l;
    return t->nlits++;
}

/* A return of the inlined function f: a jump to the code after its call, set when the translation of f ends. */
static void kj_ret_jump(T *t, F *f)
{
    int j = kj_emit(t, kj_op(IR_JMP, 0, 0, 0));
    f->rets = ir_must(realloc(f->rets, (f->nrets + 1) * sizeof(int)));
    f->rets[f->nrets++] = j;
}

static int kj_closure_writes(T *t, int c, JSFunctionBytecode *cb, F **mapf, int *mapi);

/* The call at op pos of f, with the stack st[0..sp), of the function fnv with the n arguments a and the receiver recv
   (or NULL), inlined: its result in *res. Returns 1 when the function never returns there (each path leaves), 0, or
   -1 when the translation stops. */
static int kj_inline(T *t, F *f, sv *st, int sp, int pos, sv fnv, sv *a, int n, const sv *recv, sv *res)
{
    uint16_t r;
    int rk;
    f->cst = st;
    f->csp = sp;
    f->cpc = pos;
    if (fnv.k == V_CLOS && kj_closure_writes(t, fnv.r, t->clos[fnv.r].b, NULL, NULL))
        return -1;
    if (kj_translate(t, fnv.k == V_CLOS ? NULL : fnv.obj, fnv.r, fnv.k == V_CLOS ? -1 : fnv.r, f, a, n, recv,
                     f->depth + 1, &r, &rk))
        return -1;
    if (rk == KR_NONE)
        return 1;
    /* a call that returns undefined: only a statement may use it */
    *res = rk == KR_UNDEF ? (sv){.k = V_UNDEF} : rk == KR_LIT ? (sv){.k = V_LIT, .r = r} : kj_num(r);
    res->isbool = rk == KR_BOOL;
    return 0;
}

/* Captured variable idx of f, followed through the closures that the code made: a variable of the frame of a maker,
   whose index it returns with *owner that frame; or -1, with *owner a function of real var_refs and *ref the index
   there. */
static int kj_closure_var(T *t, F *f, int idx, F **owner, int *ref)
{
    while (f->clos >= 0) {
        JSClosureVar *cv = &f->b->closure_var[idx];
        F *maker = t->clos[f->clos].maker;
        if (cv->closure_type == JS_CLOSURE_ARG)
            return *owner = maker, cv->var_idx;
        if (cv->closure_type == JS_CLOSURE_LOCAL)
            return *owner = maker, maker->nargs + cv->var_idx;
        idx = cv->var_idx;
        f = maker;
    }
    *owner = f;
    *ref = idx;
    return -1;
}

/* Before a call of closure c: each variable of a frame of the translation that the bytecode cb writes, through
   closure_var entries that name the variables of map (frame and index, or a NULL frame), holds a number in its home
   register (each read of a captured variable takes a copy) that the translation does not know, so that each path of the closure leaves it in the same place. map is
   NULL for c itself. Returns -1 when one holds another value. */
static int kj_closure_writes(T *t, int c, JSFunctionBytecode *cb, F **mapf, int *mapi)
{
    F *of[KJ_MAX_CLOS_VARS];
    int oi[KJ_MAX_CLOS_VARS];
    if (cb->closure_var_count > KJ_MAX_CLOS_VARS)
        return kj_fail(t, "a closure with too many captured variables");
    for (int idx = 0; idx < cb->closure_var_count; idx++) {
        JSClosureVar *cv = &cb->closure_var[idx];
        F *maker = t->clos[c].maker;
        if (mapf) {
            of[idx] = cv->closure_type == JS_CLOSURE_REF ? mapf[cv->var_idx] : NULL;
            oi[idx] = cv->closure_type == JS_CLOSURE_REF ? mapi[cv->var_idx] : -1;
        } else if (cv->closure_type == JS_CLOSURE_ARG || cv->closure_type == JS_CLOSURE_LOCAL) {
            of[idx] = maker;
            oi[idx] = cv->closure_type == JS_CLOSURE_ARG ? cv->var_idx : maker->nargs + cv->var_idx;
        } else {
            int ref;
            oi[idx] = maker->clos >= 0 ? kj_closure_var(t, maker, cv->var_idx, &of[idx], &ref) : -1;
            if (oi[idx] < 0)
                of[idx] = NULL;
        }
    }
    const uint8_t *code = cb->byte_code_buf;
    for (int pos = 0; pos < cb->byte_code_len; pos += short_opcode_info(code[pos]).size) {
        int op = code[pos], idx;
        if (op >= OP_put_var_ref0 && op <= OP_put_var_ref3)
            idx = op - OP_put_var_ref0;
        else if (op >= OP_set_var_ref0 && op <= OP_set_var_ref3)
            idx = op - OP_set_var_ref0;
        else if (op == OP_put_var_ref || op == OP_put_var_ref_check || op == OP_set_var_ref)
            idx = get_u16(code + pos + 1);
        else
            continue;
        F *g = of[idx];
        int i = oi[idx];
        if (!g || (g->region && t->vcap[i]))
            continue;
        sv *v = &g->var[i];
        if (v->k != V_NUM || v->orundef || kj_wide(t, g, i))
            return kj_fail(t, "a closure that writes a variable of its maker that holds no number");
        v->known = 0;
    }
    for (int k = 0; k < cb->cpool_count; k++)
        if (JS_VALUE_GET_TAG(cb->cpool[k]) == JS_TAG_FUNCTION_BYTECODE &&
            kj_closure_writes(t, c, JS_VALUE_GET_PTR(cb->cpool[k]), of, oi))
            return -1;
    return 0;
}

/* A number of a variable that a closure captures, as a stack value or an argument: a copy of its register, which a
   write of the closure, on a path that this frame does not see, leaves alone. */
static sv kj_copy_captured(T *t, F *g, int i, sv v)
{
    if (v.k != V_NUM || v.orundef || !kj_captured(g->b, g->nargs, i))
        return v;
    sv c = v;
    c.r = kj_reg(t);
    kj_emit(t, kj_op(IR_MOV, c.r, v.r, 0));
    return c;
}

static int kj_body(T *t, F *f)
{
    JSFunctionBytecode *b = f->b;
    const uint8_t *code = b->byte_code_buf;
    int len = b->byte_code_len;
    sv st[KJ_MAX_STACK], pre[KJ_MAX_STACK]; /* the stack, and the stack before the op: where an exit goes on */
    int sp = 0, presp = 0;
    int dead = 0;
    int cap; /* the capture of a read or write of a captured variable */
    sv cv;   /* the value of a write to it */
    F *g;    /* a read of variable vi of frame g: this one, or the maker of the closure that this code is */
    int vi;
#define REFUSE(x) do { (void)(x); goto refused; } while (0)
/* an operation outside the subset, which a path that may not run can leave for the interpreter */
#define LEAVE(x) do { (void)(x); t->leave = 1; goto refused; } while (0)
#define PUSH(v) do { if (sp == KJ_MAX_STACK) REFUSE(kj_fail(t, "stack overflow")); st[sp++] = (v); } while (0)
#define POP() (sp > 0 ? st[--sp] : (sv){.k = V_UNDEF})

    for (int pos = f->region ? f->lo : 0;;) {
        if (pos == len) {
            /* a conditional jump back to code that no path reached yet: the translation goes on there */
            if (!dead)
                return kj_fail(t, "the end of the code without a return");
            pos = 0;
            while (pos < len && !(f->snap[pos] && f->posmap[pos] < 0))
                pos++;
            if (pos == len)
                break;
        }
        if (f->posmap[pos] >= 0 && !dead && f->head[pos]) {
            /* the body of a for-of loop runs into its step, which the loop entered at */
            if (kj_flow(t, f, pos, st, sp))
                return -1;
            kj_jump(t, f, kj_op(IR_JMP, 0, 0, 0), pos);
            dead = 1;
        }
        if (f->posmap[pos] >= 0) {
            /* code that a jump back translated already: a path from above may not run into it */
            if (!dead)
                return kj_fail(t, "a path into code that a jump back translated, at %d", pos);
            pos += short_opcode_info(code[pos]).size;
            continue;
        }
        if (kj_outside(f, pos)) {
            /* the code of a loop runs into the code after it, which no jump out of the loop reaches: kj_cond */
            if (!dead)
                kj_loop_end(t, f, st, sp, pos);
            dead = 1;
            pos += short_opcode_info(code[pos]).size;
            continue;
        }
        if (!dead && (f->snap[pos] || f->head[pos]) && kj_flow(t, f, pos, st, sp))
            return -1;
        if (f->snap[pos]) {
            sp = f->snap[pos]->n;
            memcpy(st, f->snap[pos]->v, sp * sizeof(sv));
            memcpy(f->var, f->snap[pos]->v + sp, f->nvars * sizeof(sv));
            dead = 0;
        }
        int op = code[pos];
        int size = short_opcode_info(op).size;
        const uint8_t *arg = code + pos + 1;
        if (dead) {
            pos += size;
            continue;
        }
        if (t->nregs > KJ_MAX_REGS || t->nops > KJ_MAX_OPS)
            return kj_fail(t, "a function too large to compile, at %d", pos);
        f->posmap[pos] = t->nops;
        int next = pos + size, nops = t->nops, nexits = t->nexits;
        memcpy(pre, st, sp * sizeof(sv));
        presp = sp;
        switch (op) {
        case OP_push_minus1: case OP_push_0: case OP_push_1: case OP_push_2: case OP_push_3:
        case OP_push_4: case OP_push_5: case OP_push_6: case OP_push_7:
        case OP_push_i8: case OP_push_i16: case OP_push_i32: case OP_push_const8: case OP_push_const: {
            sv v;
            if (!kj_push_num(t, b, code + pos, &v)) {
                int idx = op == OP_push_const8 ? arg[0] : op == OP_push_const ? (int)get_u32(arg) : -1;
                JSValue c = idx >= 0 ? b->cpool[idx] : JS_UNDEFINED;
                if (JS_VALUE_GET_TAG(c) != JS_TAG_STRING)
                    LEAVE(kj_fail(t, "a constant that is not a number or a string, at %d", pos));
                int slot = kj_text(t, JS_VALUE_GET_STRING(c));
                if (slot < 0)
                    REFUSE(kj_fail(t, "too many arrays"));
                v = (sv){.k = V_STR, .r = (uint16_t)slot};
            }
            PUSH(v);
            break;
        }
        case OP_push_atom_value: case OP_push_empty_string: {
            /* a string literal: the atom is a flat string */
            JSAtom atom = op == OP_push_empty_string ? JS_ATOM_empty_string : get_u32(arg);
            if (__JS_AtomIsTaggedInt(atom) || t->ctx->rt->atom_array[atom]->atom_type != JS_ATOM_TYPE_STRING)
                LEAVE(kj_fail(t, "a constant that is not a number or a string, at %d", pos));
            int slot = kj_text(t, t->ctx->rt->atom_array[atom]);
            if (slot < 0)
                REFUSE(kj_fail(t, "too many arrays"));
            PUSH(((sv){.k = V_STR, .r = (uint16_t)slot}));
            break;
        }
        case OP_push_true: case OP_push_false: PUSH(kj_known(t, op == OP_push_true)); break;
        case OP_fclosure8: case OP_fclosure: {
            /* a closure: its bytecode is a constant, inlined at each call; any other use of it stays outside */
            JSFunctionBytecode *cb = JS_VALUE_GET_PTR(b->cpool[op == OP_fclosure8 ? arg[0] : get_u32(arg)]);
            if (cb->func_kind != JS_FUNC_NORMAL)
                LEAVE(kj_fail(t, "a generator or async closure, at %d", pos));
            if (t->nclos == KJ_MAX_CLOS)
                REFUSE(kj_fail(t, "too many closures"));
            t->clos[t->nclos] = (kclos){cb, JS_ATOM_NULL, f};
            PUSH(((sv){.k = V_CLOS, .r = (uint16_t)t->nclos++}));
            break;
        }
        case OP_undefined: PUSH(((sv){.k = V_UNDEF})); break;
        case OP_set_name:
            /* the name of a closure, which an exit gives the closure that it makes */
            if (!sp || st[sp - 1].k != V_CLOS)
                LEAVE(kj_fail(t, "a name given to a value other than a closure, at %d", pos));
            t->clos[st[sp - 1].r].name = get_u32(arg);
            break;
        case OP_object: {
            int l = kj_lit(t, (klit){0});
            if (l < 0)
                goto refused;
            PUSH(((sv){.k = V_LIT, .r = (uint16_t)l}));
            break;
        }
        case OP_define_field: {
            JSAtom atom = get_u32(arg);
            sv v = kj_value(t, POP()), o = sp ? st[sp - 1] : (sv){.k = V_NONE};
            if (o.k != V_LIT || t->lits[o.r].arr || !kj_held(v))
                LEAVE(kj_fail(t, "a field of an object literal outside the subset, at %d", pos));
            klit *l = &t->lits[o.r];
            if (l->n == KJ_MAX_LIT_FIELDS)
                REFUSE(kj_fail(t, "an object literal with too many fields"));
            l->atoms[l->n] = atom;
            l->vals[l->n++] = kj_own_reg(t, v);
            break;
        }
        case OP_array_from: {
            int n = get_u16(arg);
            if (n > KJ_MAX_LIT_FIELDS || n > sp)
                REFUSE(kj_fail(t, "an array literal with too many elements"));
            for (int i = sp - n; i < sp; i++)
                if (!kj_held(st[i] = kj_value(t, st[i])))
                    LEAVE(kj_fail(t, "an element of an array literal outside the subset, at %d", pos));
            klit lit = {.n = n, .arr = 1};
            for (int i = 0; i < n; i++)
                lit.vals[i] = kj_own_reg(t, st[sp - n + i]);
            int l = kj_lit(t, lit);
            if (l < 0)
                goto refused;
            sp -= n;
            PUSH(((sv){.k = V_LIT, .r = (uint16_t)l}));
            break;
        }
        case OP_for_of_start: {
            /* destructuring an array literal or a plain array: its iterator is an index that the translation knows; a
               for-of loop jumps to its next step first */
            sv a = sp ? st[sp - 1] : (sv){.k = V_NONE};
            int loop = code[next] != OP_for_of_next;
            /* the iterator of a.entries() is its own iterator: a loop over it goes over the array */
            int pairs = a.k == V_ITER && a.pairs && a.cb == 1 && a.ca == 0;
            if (pairs && !loop)
                LEAVE(kj_fail(t, "a destructuring of an iterator, at %d", pos));
            if (pairs)
                a = (sv){.k = V_ARR, .r = a.r};
            int lit = a.k == V_LIT && t->lits[a.r].arr, plain = a.k == V_ARR && t->arr_type[a.r] == IRA_JSV;
            /* a for-of loop over a literal: its elements are numbers of one kind, chosen by the index */
            for (int i = 0; loop && lit && i < t->lits[a.r].n; i++) {
                sv e = t->lits[a.r].vals[i];
                if (e.k != V_NUM || e.isbool != t->lits[a.r].vals[0].isbool)
                    LEAVE(kj_fail(t, "a for-of loop over a literal of values other than numbers, at %d", pos));
            }
            if (loop && !(f->head[kj_target(code, next)] && code[kj_target(code, next)] == OP_for_of_next))
                LEAVE(kj_fail(t, "a for-of loop of another shape, at %d", pos));
            if (!lit && !plain)
                LEAVE(kj_fail(t, "an iteration of a value other than an array literal or a plain array, at %d", pos));
            if (!kj_iter_ok(t->ctx) || (plain && !kj_array_iter_ok(t->ctx, t->arrobj[a.r])))
                LEAVE(kj_fail(t, "an array iteration that may run JS (a changed iterator or a `return`), at %d", pos));
            /* the iterator reads the length property: a length past the elements gives undefined there */
            if (plain && !kj_length_ok(t->arrobj[a.r]))
                LEAVE(kj_fail(t, "an iteration of an array whose length is past its elements, at %d", pos));
            t->k.iterates = 1;
            if (plain) {
                t->k.iters |= (uint64_t)1 << a.r;
                t->k.lengths |= (uint64_t)1 << a.r;
            }
            st[sp - 1] = (sv){.k = V_ITER, .r = a.r, .cb = (uint16_t)plain, .pairs = (uint8_t)pairs};
            if (loop) {
                /* a for-of loop: the index of the next element in a register of its own */
                st[sp - 1].cb = plain ? 2 : 3;
                st[sp - 1].ca = kj_reg(t);
                kj_emit(t, kj_op(IR_MOV, st[sp - 1].ca, kj_const(t, 0), 0));
            }
            PUSH(((sv){.k = V_NEXT}));
            PUSH(((sv){.k = V_CATCH}));
            break;
        }
        case OP_for_of_next: {
            int at = sp - 3 - arg[0];
            if (at < 0 || st[at].k != V_ITER)
                LEAVE(kj_fail(t, "an iteration of a value other than an array literal, at %d", pos));
            sv *it = &st[at];
            if (it->cb == 3) {
                /* the step of a for-of loop over a literal: its length is fixed, and its element at the index is a
                   number that a chain of moves picks */
                sv it2 = *it;
                klit *l = &t->lits[it2.r];
                uint16_t n = kj_const(t, l->n), done = kj_reg(t);
                kj_bool(t, (sv){.k = V_CMP, .ca = it2.ca, .cb = n, .cond = IRC_GE}, done);
                sv v = kj_num(kj_reg(t));
                v.isbool = l->n ? l->vals[0].isbool : 0;
                kj_emit(t, kj_op(IR_MOV, v.r, l->n ? l->vals[0].r : kj_const(t, NAN), 0));
                for (int i = 1; i < l->n; i++) {
                    irop skip = kj_op(IR_JNOT, 0, it2.ca, kj_const(t, i));
                    skip.c = IRC_EQ;
                    skip.t = (uint32_t)t->nops + 2;
                    kj_emit(t, skip);
                    kj_emit(t, kj_op(IR_MOV, v.r, l->vals[i].r, 0));
                }
                kj_emit(t, kj_op(IR_ADD, it2.ca, it2.ca, kj_const(t, 1)));
                PUSH(v);
                sv d = kj_num(done);
                d.isbool = 1;
                PUSH(d);
                break;
            }
            if (it->cb == 2) {
                /* the step of a for-of loop: the length again at each step, as %ArrayIteratorPrototype%.next reads it;
                   done past the end, else the element at the index, which then moves on */
                sv it2 = *it;
                uint16_t len = kj_reg(t), done = kj_reg(t);
                irop o = kj_op(IR_LEN, len, 0, 0);
                o.c = it2.r;
                kj_emit(t, o);
                kj_bool(t, (sv){.k = V_CMP, .ca = it2.ca, .cb = len, .cond = IRC_GE}, done);
                irop skip = kj_op(IR_JNOT, 0, it2.ca, len);
                skip.c = IRC_LT;
                int at_skip = kj_emit(t, skip);
                sv v;
                if (kj_element(t, f, pre, presp, pos, it2.r, it2.ca, &v))
                    goto refused;
                if (it2.pairs) {
                    /* the [index, element] that next makes: a literal, which the destructuring after it reads */
                    int l = kj_lit(t, (klit){.n = 2, .arr = 1, .vals = {kj_own_reg(t, kj_num(it2.ca)), v}});
                    if (l < 0)
                        goto refused;
                    v = (sv){.k = V_LIT, .r = (uint16_t)l};
                }
                t->ops[at_skip].t = (uint32_t)t->nops;
                kj_emit(t, kj_op(IR_ADD, it2.ca, it2.ca, kj_const(t, 1)));
                PUSH(v);
                sv d = kj_num(done);
                d.isbool = 1;
                PUSH(d);
                break;
            }
            if (it->cb) {
                /* an element of a plain array; one that the pattern skips (`[, a]`) is not read. Past the end the
                   read leaves for the interpreter, whose iterator gives undefined there. */
                sv v = {.k = V_UNDEF};
                if (!(code[next] == OP_drop && code[next + 1] == OP_drop) &&
                    kj_element(t, f, pre, presp, pos, it->r, kj_const(t, it->ca), &v))
                    goto refused;
                PUSH(v);
                PUSH(kj_known(t, 0));
                it->ca++;
                break;
            }
            klit *l = &t->lits[it->r];
            int done = it->ca >= l->n;
            PUSH(done ? (sv){.k = V_UNDEF} : l->vals[it->ca]);
            PUSH(kj_known(t, done));
            it->ca = done ? KJ_DONE : it->ca + 1;
            break;
        }
        case OP_iterator_close:
            /* kj_iter_ok: no `return` to call */
            if (sp < 3 || st[sp - 3].k != V_ITER)
                LEAVE(kj_fail(t, "an iteration of a value other than an array literal, at %d", pos));
            sp -= 3;
            break;
        case OP_to_object: {
            /* destructuring: an object stays itself */
            sv o = sp ? st[sp - 1] : (sv){.k = V_NONE};
            if (o.k != V_LIT && o.k != V_OBJ)
                LEAVE(kj_fail(t, "a destructuring of a value that is not an object, at %d", pos));
            break;
        }
        case OP_push_this:
            /* the receiver of a method call that the code inlined: an object whose fields it reads and writes */
            if (f->recv.k != V_OBJ)
                LEAVE(kj_fail(t, "`this` outside a method call on an object, at %d", pos));
            PUSH(f->recv);
            break;
        case OP_null: PUSH(((sv){.k = V_NULL})); break;
        case OP_is_undefined: case OP_is_null: case OP_is_undefined_or_null: {
            /* a missing argument, or a default parameter: the translation knows the kind of each value */
            sv v = POP();
            if (v.orundef && op != OP_is_null) {
                /* a number or undefined: its flag; a copy under it (`x ?? d`) is a number where the test is false */
                for (int i = 0; i < sp; i++)
                    if (st[i].k == V_NUM && st[i].orundef && st[i].ur == v.ur)
                        st[i] = kj_num(st[i].r);
                PUSH(((sv){.k = V_CMP, .ca = v.ur, .cb = kj_const(t, 1), .cond = IRC_EQ}));
                break;
            }
            PUSH(kj_known(t, op == OP_is_undefined ? v.k == V_UNDEF
                             : op == OP_is_null    ? v.k == V_NULL
                                                   : v.k == V_UNDEF || v.k == V_NULL));
            break;
        }
        case OP_lnot: {
            sv v = POP();
            int known = kj_truthy(v);
            if (known >= 0) {
                PUSH(kj_known(t, !known));
            } else if (v.k == V_CMP) {
                v.neg ^= 1;
                PUSH(v);
            } else if (v.k == V_NUM) {
                /* !x is true for 0, -0, and NaN: d = 1, then 0 unless x is false */
                sv d = kj_num(kj_reg(t));
                d.isbool = 1;
                kj_emit(t, kj_op(IR_MOV, d.r, kj_const(t, 1), 0));
                irop o = kj_op(IR_JFALSE, 0, v.r, 0);
                o.t = (uint32_t)t->nops + 2;
                kj_emit(t, o);
                kj_emit(t, kj_op(IR_MOV, d.r, kj_const(t, 0), 0));
                PUSH(d);
            } else if (v.k == V_STR) {
                v = kj_nonempty(t, v.r);
                v.neg = 1;
                PUSH(v);
            } else {
                REFUSE(kj_fail(t, "! of a value outside the subset, at %d", pos));
            }
            break;
        }

        case OP_set_loc_uninitialized: {
            int i = f->nargs + get_u16(arg);
            if (f->region && t->vcap[i])
                LEAVE(kj_fail(t, "a captured variable back before its initialization, at %d", pos));
            f->var[i] = (sv){.k = V_NONE, .none = NONE_UNINIT};
            break;
        }
        case OP_get_loc: case OP_get_loc_check: case OP_get_loc8:
        case OP_get_loc0: case OP_get_loc1: case OP_get_loc2: case OP_get_loc3:
        case OP_get_arg: case OP_get_arg0: case OP_get_arg1: case OP_get_arg2: case OP_get_arg3: {
            g = f;
            vi = kj_var(f, op, arg);
        get_local:
            if (vi >= 0 && g->region && t->vcap[vi]) {
                cap = kj_capture(t, KC_IN, vi, kj_frame_cell(t->sf, vi));
                goto get_capture;
            }
            if (vi >= 0 && g->var[vi].k == V_KEEP)
                LEAVE(kj_fail(t, "a variable of the frame whose value is outside the subset, at %d", pos));
            /* undefined before an assignment, or a ReferenceError before the initialization */
            if (vi >= 0 && g->var[vi].k == V_NONE && g->var[vi].none == NONE_UNKNOWN)
                kj_widen(t, g, vi);
            if (vi < 0 || g->var[vi].k == V_NONE)
                REFUSE(kj_fail(t, "a variable with no value, or another value on another path, at %d", pos));
            sv v = g->var[vi];
            if (v.orundef) {
                /* a number or undefined: a test for undefined or null reads its flag; any other use takes a number,
                   and leaves for the interpreter on undefined */
                int n1 = code[next], at2 = next + short_opcode_info(n1).size, n2 = at2 < len ? code[at2] : -1;
                int eq = n2 == OP_strict_eq || n2 == OP_strict_neq || n2 == OP_eq || n2 == OP_neq;
                int self = n1 == OP_strict_eq || n1 == OP_strict_neq || n1 == OP_eq || n1 == OP_neq;
                /* `undefined` is a read of the global, which get_var gives as undefined */
                int nothing = n1 == OP_undefined || n1 == OP_null ||
                              (n1 == OP_get_var && get_u32(code + next + 1) == JS_ATOM_undefined);
                int test = (nothing && eq) || n1 == OP_is_undefined || n1 == OP_is_null ||
                           n1 == OP_is_undefined_or_null || (n1 == OP_dup && n2 == OP_is_undefined_or_null) ||
                           (self && sp && (st[sp - 1].k == V_UNDEF || st[sp - 1].k == V_NULL));
                if (!test) {
                    kj_leave_if(t, f, pre, presp, pos, v.ur, 1, "a read of a variable that holds undefined");
                    v = kj_num(v.r);
                }
            }
            PUSH(kj_copy_captured(t, g, vi, v));
            break;
        }
        case OP_put_loc: case OP_put_loc_check: case OP_put_loc8: case OP_set_loc: case OP_set_loc8:
        case OP_put_loc0: case OP_put_loc1: case OP_put_loc2: case OP_put_loc3:
        case OP_set_loc0: case OP_set_loc1: case OP_set_loc2: case OP_set_loc3:
        case OP_put_arg: case OP_put_arg0: case OP_put_arg1: case OP_put_arg2: case OP_put_arg3:
        case OP_set_arg: case OP_set_arg0: case OP_set_arg1: case OP_set_arg2: case OP_set_arg3: {
            int i = kj_var(f, op, arg);
            if (i >= 0 && f->region && t->vcap[i]) {
                cv = kj_value(t, POP());
                cap = kj_capture(t, KC_IN, i, kj_frame_cell(t->sf, i));
                goto put_capture;
            }
            sv v = kj_value(t, POP());
            if (i < 0 || (op == OP_put_loc_check && f->var[i].k == V_NONE))
                REFUSE(kj_fail(t, "a write before the initialization, at %d", pos));
            if (kj_wide(t, f, i) && (v.k == V_UNDEF || (v.k == V_NUM && !v.isbool))) {
                /* a number or undefined: its value in its home, and 1 in its flag when undefined */
                uint16_t u = kj_const(t, v.k == V_UNDEF);
                sv w = kj_assign(t, st, sp, f->home[i], v.k == V_UNDEF ? kj_num(kj_const(t, NAN)) : v);
                kj_unalias(t, st, sp, f->uhome[i]);
                if (u != f->uhome[i])
                    kj_emit(t, kj_op(IR_MOV, f->uhome[i], u, 0));
                f->var[i] = (sv){.k = V_NUM, .r = w.r, .orundef = 1, .ur = f->uhome[i]};
                if (kj_is_set(op))
                    PUSH(v.k == V_UNDEF ? v : kj_num(w.r));
                break;
            }
            if (v.k == V_NUM)
                v = kj_assign(t, st, sp, f->home[i], v);
            else if (v.k != V_ARR && v.k != V_STR && v.k != V_OBJ && v.k != V_REC && v.k != V_LIT && v.k != V_UNDEF &&
                     v.k != V_NULL && v.k != V_FUNC && v.k != V_CLOS)
                REFUSE(kj_fail(t, "a variable that takes a value outside the subset, at %d", pos));
            f->var[i] = v;
            if (kj_is_set(op))
                PUSH(kj_copy_captured(t, f, i, v));
            break;
        }

        case OP_get_var_ref: case OP_get_var_ref_check:
        case OP_get_var_ref0: case OP_get_var_ref1: case OP_get_var_ref2: case OP_get_var_ref3: {
            int idx = (op >= OP_get_var_ref0 && op <= OP_get_var_ref3) ? op - OP_get_var_ref0 : get_u16(arg), ref;
            vi = kj_closure_var(t, f, idx, &g, &ref);
            if (vi >= 0)
                goto get_local;
            cap = kj_capture(t, g->src, ref, g->var_refs[ref]->pvalue);
        get_capture:
            if (cap < 0)
                goto refused;
            kcap *c = &t->caps[cap];
            sv s = {.k = c->kind, .r = c->r}; /* V_ARR, V_STR, V_OBJ */
            if (c->kind == V_NUM) {
                /* a copy: a later write to the variable leaves this value alone */
                s = kj_num(kj_reg(t));
                s.isbool = c->isbool;
                kj_emit(t, kj_op(IR_MOV, s.r, c->r, 0));
            } else if (c->kind == V_FUNC) {
                s = (sv){.k = V_FUNC, .r = (uint16_t)cap, .obj = JS_VALUE_GET_OBJ(*t->cells[cap])};
            }
            PUSH(s);
            break;
        }
        case OP_put_var_ref: case OP_put_var_ref_check: case OP_set_var_ref:
        case OP_put_var_ref0: case OP_put_var_ref1: case OP_put_var_ref2: case OP_put_var_ref3:
        case OP_set_var_ref0: case OP_set_var_ref1: case OP_set_var_ref2: case OP_set_var_ref3: {
            int idx = op >= OP_put_var_ref0 && op <= OP_put_var_ref3   ? op - OP_put_var_ref0
                      : op >= OP_set_var_ref0 && op <= OP_set_var_ref3 ? op - OP_set_var_ref0
                                                                       : get_u16(arg);
            cv = kj_value(t, POP());
            F *owner;
            int ref, i = kj_closure_var(t, f, idx, &owner, &ref);
            if (i >= 0 && owner->region && t->vcap[i]) {
                cap = kj_capture(t, KC_IN, i, kj_frame_cell(t->sf, i));
                goto put_capture;
            }
            if (i >= 0) {
                /* a variable of the frame that made the closure that this code is: its register, as a write there */
                /* a number in its home register, unknown, on each path (kj_closure_writes) */
                sv v = cv;
                if (v.k != V_NUM || v.orundef || v.isbool != owner->var[i].isbool)
                    LEAVE(kj_fail(t, "a write of a closure to a variable of its maker of another kind, at %d", pos));
                /* no value on a stack, and no argument, holds its register: each read takes a copy */
                if (v.r != owner->home[i])
                    kj_emit(t, kj_op(IR_MOV, owner->home[i], v.r, 0));
                v.r = owner->home[i];
                v.known = 0;
                owner->var[i] = v;
                if (kj_is_set(op))
                    PUSH(kj_copy_captured(t, owner, i, v));
                break;
            }
            cap = kj_capture(t, owner->src, ref, owner->var_refs[ref]->pvalue);
        put_capture:
            if (cap < 0)
                goto refused;
            /* the variable holds a value of the subset at each entry, so put_var_ref_check finds it initialized */
            sv v = cv;
            kcap *c = &t->caps[cap];
            if (c->kind == V_ARR && v.k == V_ARR && t->k.arr_cls[c->r] == t->k.arr_cls[v.r]) {
                /* an array of the same class: its slot takes the array, and the variable takes it when the code ends */
                if (v.r != c->r) {
                    if (kj_unalias_slot(t, f, pos, st, sp, c->r))
                        goto refused;
                    irop o = kj_op(IR_ASET, 0, v.r, 0);
                    o.c = c->r;
                    kj_emit(t, o);
                    c->written = 1;
                }
                v.r = c->r;
            } else if (c->kind != V_NUM || v.k != V_NUM || c->isbool != v.isbool) {
                LEAVE(kj_fail(t, "a write to a captured variable of another kind, at %d", pos));
            } else {
                kj_emit(t, kj_op(IR_MOV, c->r, v.r, 0));
                c->written = 1;
                t->livein[c->r] |= 4;
            }
            if (kj_is_set(op))
                PUSH(v);
            break;
        }
        case OP_get_var: {
            JSAtom atom = get_u32(arg);
            char name[16];
            JS_AtomGetStr(t->ctx, name, sizeof name, atom);
            if (atom == JS_ATOM_Math) {
                PUSH(((sv){.k = V_MATH}));
            } else if (atom == JS_ATOM_undefined) {
                /* a read-only property of the global object */
                PUSH(((sv){.k = V_UNDEF}));
            } else if (!strcmp(name, "Infinity") || !strcmp(name, "NaN")) {
                /* read-only properties of the global object */
                PUSH(kj_num(kj_const(t, name[0] == 'N' ? NAN : INFINITY)));
            } else {
                LEAVE(kj_fail(t, "a global other than Math, Infinity, and NaN, at %d", pos));
            }
            break;
        }
        case OP_get_field: case OP_get_field2: {
            JSAtom atom = get_u32(arg);
            sv o = POP(), s;
            char name[16] = "";
            if (o.k == V_STR || o.k == V_ARR)
                JS_AtomGetStr(t->ctx, name, sizeof name, atom);
            if (o.k == V_MATH) {
                JSObject *math;
                JSProperty *pr;
                JSShapeProperty *prs;
                if (kj_absent(t, JS_VALUE_GET_OBJ(t->ctx->global_var_obj), JS_ATOM_Math) ||
                    kj_prop(t, JS_VALUE_GET_OBJ(t->ctx->global_obj), JS_ATOM_Math, &math))
                    goto refused;
                o.obj = math; /* the guard holds it */
                if (!(prs = kj_own(t, math, atom, &pr)))
                    REFUSE(kj_fail(t, "a Math property outside the subset, at %d", pos));
                double d;
                if (JS_VALUE_GET_TAG(pr->u.value) == JS_TAG_OBJECT) {
                    JSObject *fobj;
                    if (kj_prop(t, math, atom, &fobj))
                        goto refused;
                    s = (sv){.k = V_MATHFN, .obj = fobj};
                } else if (kj_number(pr->u.value, &d) && !(prs->flags & (JS_PROP_WRITABLE | JS_PROP_CONFIGURABLE))) {
                    /* Math.PI and the other constants cannot change */
                    s = kj_num(kj_const(t, d));
                } else {
                    REFUSE(kj_fail(t, "a Math property outside the subset, at %d", pos));
                }
            } else if (o.k == V_ARR && op == OP_get_field2 && t->arr_type[o.r] != IRA_JSV) {
                /* a.fill: kj_fill_ok checks the lookup at each entry */
                if (!kj_fill_ok(t->arrobj[o.r], atom))
                    LEAVE(kj_fail(t, "an array method other than fill, at %d", pos));
                /* the guard checks one name: a second name of the same method stays in the interpreter */
                if (t->k.fills && atom != t->k.fill)
                    REFUSE(kj_fail(t, "fill under two names, at %d", pos));
                t->k.fill = atom;
                t->k.fills |= (uint64_t)1 << o.r;
                s = (sv){.k = V_FILL, .r = o.r};
            } else if (o.k == V_ARR && op == OP_get_field2 && !strcmp(name, "entries")) {
                /* a.entries of a plain array (a typed array took the branch above): kj_entries_ok checks the lookup at
                   each entry */
                if (!kj_entries_ok(t->ctx, t->arrobj[o.r], atom))
                    LEAVE(kj_fail(t, "an entries that is not the built-in one, at %d", pos));
                t->k.entries = atom;
                t->k.pairs |= (uint64_t)1 << o.r;
                s = (sv){.k = V_ENTRIES, .r = o.r};
            } else if (o.k == V_REC) {
                /* a field of a record: the held shape fixes its slot, and an element read of the slot reads it */
                JSProperty *pr;
                JSShapeProperty *prs = find_own_property(&pr, t->arrobj[o.r], atom);
                double d;
                if (!prs || (prs->flags & JS_PROP_TMASK) != JS_PROP_NORMAL || !kj_number(pr->u.value, &d))
                    LEAVE(kj_fail(t, "a field of a record that holds no number, at %d", pos));
                s = kj_num(kj_reg(t));
                irop ld = kj_op(IR_LOADJ, s.r, kj_const(t, (double)(pr - t->arrobj[o.r]->prop)), 0);
                ld.c = o.r;
                ld.t = (uint32_t)kj_exit(t, f, pre, presp, pos, "a field read of a record that found no number");
                kj_emit(t, ld);
            } else if (o.k == V_STR && op == OP_get_field2 && !strcmp(name, "charCodeAt")) {
                /* the built-in method of String.prototype, which a guard checks at each entry */
                JSObject *fobj;
                if (kj_prop(t, JS_VALUE_GET_OBJ(t->ctx->class_proto[JS_CLASS_STRING]), atom, &fobj))
                    goto refused;
                if (fobj->class_id != JS_CLASS_C_FUNCTION || fobj->u.cfunc.c_function.generic != js_string_charCodeAt)
                    LEAVE(kj_fail(t, "a charCodeAt that is not the built-in one, at %d", pos));
                s = (sv){.k = V_CHARAT, .r = o.r, .obj = fobj};
            } else if (o.k == V_OBJ) {
                /* get_field2 keeps the object for a write (o.n++, o.n += d) or a call, which wants a function */
                if (kj_read(t, o.r, atom, &s))
                    goto refused;
            } else if (o.k == V_LIT && !t->lits[o.r].arr) {
                /* a field of a literal: a missing one would read the prototype chain */
                klit *l = &t->lits[o.r];
                int i = l->n - 1;
                while (i >= 0 && l->atoms[i] != atom)
                    i--;
                if (i < 0)
                    LEAVE(kj_fail(t, "a field that an object literal lacks, at %d", pos));
                s = l->vals[i];
            } else {
                LEAVE(kj_fail(t, "a property read outside the subset, at %d", pos));
            }
            if (op == OP_get_field2)
                PUSH(o);
            PUSH(s);
            break;
        }
        case OP_put_field: {
            JSAtom atom = get_u32(arg);
            sv v = kj_value(t, POP()), o = POP();
            int i;
            if (o.k != V_OBJ || v.k != V_NUM)
                LEAVE(kj_fail(t, "a property write outside the subset, at %d", pos));
            if (kj_field(t, o.r, atom, &i))
                goto refused;
            /* the held shape fixes the flags: a writable plain field, written as the interpreter does in place */
            kfield *fd = &t->fields[i];
            JSProperty *pr;
            JSShapeProperty *prs = find_own_property(&pr, t->objs[o.r], atom);
            if (fd->kind != V_NUM || fd->isbool != v.isbool ||
                (prs->flags & (JS_PROP_WRITABLE | JS_PROP_LENGTH)) != JS_PROP_WRITABLE)
                REFUSE(kj_fail(t, "a write to a field of another kind, or that is not writable, at %d", pos));
            if (v.r != fd->r)
                kj_emit(t, kj_op(IR_MOV, fd->r, v.r, 0));
            fd->written = 1;
            t->livein[fd->r] |= 4;
            break;
        }

        case OP_drop: POP(); break;
        case OP_dup: { sv v = st[sp - 1]; PUSH(v); break; }
        case OP_nip: case OP_nip1: case OP_dup1: case OP_dup2: case OP_dup3: case OP_insert2: case OP_insert3:
        case OP_insert4: case OP_perm3: case OP_perm4: case OP_perm5: case OP_swap: case OP_swap2: case OP_rot3l:
        case OP_rot3r: case OP_rot4l: case OP_rot5l: {
            /* The top n values, rearranged: each digit of `out`, from the bottom up, is the index of an old value
               among the n (0 the deepest), as quickjs-opcode.h says. */
            static const struct { uint8_t op, n; const char *out; } shuffles[] = {
                {OP_nip, 2, "1"},       {OP_nip1, 3, "12"},     {OP_dup1, 2, "001"},     {OP_dup2, 2, "0101"},
                {OP_dup3, 3, "012012"}, {OP_insert2, 2, "101"}, {OP_insert3, 3, "2012"}, {OP_insert4, 4, "30123"},
                {OP_perm3, 3, "102"},   {OP_perm4, 4, "2013"},  {OP_perm5, 5, "30124"},  {OP_swap, 2, "10"},
                {OP_swap2, 4, "2301"},  {OP_rot3l, 3, "120"},   {OP_rot3r, 3, "201"},    {OP_rot4l, 4, "1230"},
                {OP_rot5l, 5, "12340"},
            };
            int k = 0;
            while (shuffles[k].op != op)
                k++;
            int n = shuffles[k].n;
            if (sp < n)
                REFUSE(kj_fail(t, "a stack too short, at %d", pos));
            sv old[5];
            memcpy(old, st + sp - n, n * sizeof(sv));
            sp -= n;
            for (const char *c = shuffles[k].out; *c; c++)
                PUSH(old[*c - '0']);
            break;
        }

        case OP_add: case OP_sub: case OP_mul: case OP_div: case OP_pow: case OP_mod:
        case OP_and: case OP_or: case OP_shl: case OP_xor: case OP_sar: case OP_shr: {
            sv y = kj_value(t, POP()), x = kj_value(t, POP());
            if (x.k != V_NUM || y.k != V_NUM)
                REFUSE(kj_fail(t, "arithmetic on a value that is not a number, at %d", pos));
            uint16_t d = kj_reg(t);
            irop o;
            switch (op) {
            case OP_add: o = kj_op(IR_ADD, d, x.r, y.r); break;
            case OP_sub: o = kj_op(IR_SUB, d, x.r, y.r); break;
            case OP_mul: o = kj_op(IR_MUL, d, x.r, y.r); break;
            case OP_div: o = kj_op(IR_DIV, d, x.r, y.r); break;
            case OP_pow: o = kj_op(IR_CALL2, d, x.r, y.r); o.fn = (void *)js_math_pow; break;
            case OP_mod: o = kj_op(IR_CALL2, d, x.r, y.r); o.fn = (void *)fmod; break;
            case OP_xor: o = kj_op(IR_XOR, d, x.r, y.r); break;
            case OP_sar: o = kj_op(IR_SAR, d, x.r, y.r); break;
            case OP_shr: o = kj_op(IR_SHR, d, x.r, y.r); break;
            case OP_and: o = kj_op(IR_AND, d, x.r, y.r); break;
            case OP_or: o = kj_op(IR_OR, d, x.r, y.r); break;
            default: o = kj_op(IR_SHL, d, x.r, y.r); break;
            }
            kj_emit(t, o);
            PUSH(kj_num(d));
            break;
        }
        case OP_neg: {
            sv x = kj_value(t, POP());
            if (x.k != V_NUM)
                REFUSE(kj_fail(t, "neg of a value that is not a number, at %d", pos));
            uint16_t d = kj_reg(t);
            kj_emit(t, kj_op(IR_NEG, d, x.r, 0));
            PUSH(kj_num(d));
            break;
        }
        case OP_post_inc: case OP_inc: case OP_post_dec: case OP_dec: {
            sv x = POP();
            /* x++ gives ToNumber(x): a boolean stays in the interpreter */
            if (x.k != V_NUM || x.isbool)
                REFUSE(kj_fail(t, "++ or -- of a value that is not a number, at %d", pos));
            uint16_t d = kj_reg(t);
            int up = op == OP_post_inc || op == OP_inc;
            kj_emit(t, kj_op(up ? IR_ADD : IR_SUB, d, x.r, kj_const(t, 1)));
            if (op == OP_post_inc || op == OP_post_dec)
                PUSH(x);
            PUSH(kj_num(d));
            break;
        }
        case OP_lt: case OP_lte: case OP_gt: case OP_gte:
        case OP_eq: case OP_neq: case OP_strict_eq: case OP_strict_neq: {
            sv y = kj_value(t, POP()), x = kj_value(t, POP());
            int xn = x.k == V_UNDEF || x.k == V_NULL, yn = y.k == V_UNDEF || y.k == V_NULL;
            if ((x.orundef && yn) || (y.orundef && xn)) {
                /* a number or undefined against undefined or null: its flag, but === null is never true */
                sv m = x.orundef ? x : y;
                int is = op == OP_eq || op == OP_strict_eq;
                if ((op == OP_strict_eq || op == OP_strict_neq) && (x.k == V_NULL || y.k == V_NULL))
                    PUSH(kj_known(t, !is));
                else
                    PUSH(((sv){.k = V_CMP, .ca = m.ur, .cb = kj_const(t, 1), .cond = is ? IRC_EQ : IRC_NE}));
                break;
            }
            if ((xn || yn) && (op == OP_eq || op == OP_neq || op == OP_strict_eq || op == OP_strict_neq)) {
                /* undefined == null; === tells them apart; neither equals a number or another value of the subset */
                int loose = op == OP_eq || op == OP_neq;
                int equal = xn && yn && (loose || x.k == y.k);
                PUSH(kj_known(t, (op == OP_eq || op == OP_strict_eq) ? equal : !equal));
                break;
            }
            int eq = op == OP_eq || op == OP_neq || op == OP_strict_eq || op == OP_strict_neq;
            if (eq && x.k == V_STR && y.k == V_STR) {
                /* two strings: each one that is not a constant is pinned to the string it holds now, so the result is
                   known */
                for (int s = 0; s < 2; s++) {
                    int slot = s ? y.r : x.r;
                    if (!t->texts[slot]) {
                        t->k.pinned |= (uint64_t)1 << slot;
                        t->k.pins[slot] = t->strings[slot];
                    }
                }
                int equal = js_string_eq(t->strings[x.r], t->strings[y.r]);
                PUSH(kj_known(t, (op == OP_eq || op == OP_strict_eq) ? equal : !equal));
                break;
            }
            if ((op == OP_strict_eq || op == OP_strict_neq) &&
                ((x.k == V_STR && y.k == V_NUM) || (x.k == V_NUM && y.k == V_STR))) {
                /* a string is no number */
                PUSH(kj_known(t, op == OP_strict_neq));
                break;
            }
            if (x.k != V_NUM || y.k != V_NUM)
                REFUSE(kj_fail(t, "a comparison of a value that is not a number, at %d", pos));
            /* true === 1 is false: a strict comparison of a boolean and a number stays in the interpreter */
            if ((op == OP_strict_eq || op == OP_strict_neq) && x.isbool != y.isbool)
                REFUSE(kj_fail(t, "a strict comparison of a boolean and a number, at %d", pos));
            uint8_t cond = op == OP_lt ? IRC_LT : op == OP_lte ? IRC_LE : op == OP_gt ? IRC_GT : op == OP_gte ? IRC_GE
                         : (op == OP_eq || op == OP_strict_eq) ? IRC_EQ : IRC_NE;
            PUSH(((sv){.k = V_CMP, .ca = x.r, .cb = y.r, .cond = cond}));
            break;
        }

        case OP_if_false: case OP_if_false8: case OP_if_true: case OP_if_true8: {
            sv c = POP();
            if (c.k == V_STR)
                c = kj_nonempty(t, c.r);
            int truthy = kj_truthy(c);
            if (truthy >= 0) {
                /* a condition that the translation knows: only the path that runs */
                if (truthy == (op == OP_if_true || op == OP_if_true8)) {
                    if (kj_goto(t, f, pos, kj_target(code, pos), st, sp, &next))
                        goto refused;
                    dead = 1;
                }
                break;
            }
            if (kj_cond(t, f, op == OP_if_false || op == OP_if_false8, c, kj_target(code, pos), st, sp))
                goto refused;
            int step = pos - short_opcode_info(OP_for_of_next).size;
            if (step >= 0 && code[step] == OP_for_of_next && f->head[step] && f->loop_end[step] == pos &&
                f->posmap[kj_target(code, pos)] < 0 && !kj_outside(f, next)) {
                /* the step of a for-of loop, which the translation entered first: the body comes next, and the code
                   after the loop waits for the paths that a break gives it */
                if (kj_flow(t, f, next, st, sp))
                    goto refused;
                kj_jump(t, f, kj_op(IR_JMP, 0, 0, 0), next);
                dead = 1;
                next = kj_target(code, pos);
            }
            break;
        }
        case OP_goto: case OP_goto8: case OP_goto16:
            if (kj_goto(t, f, pos, kj_target(code, pos), st, sp, &next))
                goto refused;
            dead = 1;
            break;

        case OP_get_array_el: {
            sv i = POP(), a = POP();
            if (a.k == V_LIT && t->lits[a.r].arr && i.k == V_NUM && !i.isbool && t->livein[i.r] == 2) {
                /* an element of an array literal at a constant index; another index reads the prototype chain */
                double d = t->constv[i.r];
                klit *l = &t->lits[a.r];
                if (!(d >= 0 && d < l->n && d == (int)d))
                    LEAVE(kj_fail(t, "an element that an array literal lacks, at %d", pos));
                PUSH(l->vals[(int)d]);
                break;
            }
            if (a.k == V_LIT)
                LEAVE(kj_fail(t, "an element of a literal at an index that the translation does not know, at %d", pos));
            /* a[true] reads the property "true", not a[1] */
            if (a.k != V_ARR || i.k != V_NUM || i.isbool)
                REFUSE(kj_fail(t, "an element read outside the subset, at %d", pos));
            /* `ta[i] ?? <constant>` on a typed array, which gives undefined past its end: dup, is_undefined_or_null,
               if_false L, drop, push, L:. Without a default, the read leaves there. A plain array leaves on undefined
               and null, so the test after its read folds. */
            int p = next, l = -1;
            sv dflt;
            if (t->arr_type[a.r] != IRA_JSV && code[p] == OP_dup && code[p + 1] == OP_is_undefined_or_null &&
                (code[p + 2] == OP_if_false || code[p + 2] == OP_if_false8)) {
                l = kj_target(code, p + 2);
                p += 2 + short_opcode_info(code[p + 2]).size;
            }
            int with_default = l >= 0 && code[p] == OP_drop && kj_push_num(t, b, code + p + 1, &dflt) &&
                               p + 1 + short_opcode_info(code[p + 1]).size == l;
            sv v;
            if (!with_default) {
                if (kj_element(t, f, pre, presp, pos, a.r, i.r, &v))
                    goto refused;
            } else {
                v = kj_num(kj_reg(t));
                irop o = kj_op(IR_LOADI, v.r, i.r, dflt.r);
                o.c = a.r;
                kj_emit(t, o);
            }
            PUSH(v);
            if (with_default)
                next = l;
            break;
        }
        case OP_get_length: {
            sv a = POP();
            if (a.k == V_LIT && t->lits[a.r].arr) {
                PUSH(kj_num(kj_const(t, t->lits[a.r].n)));
                break;
            }
            if (a.k == V_OBJ) {
                sv s;
                if (kj_read(t, a.r, JS_ATOM_length, &s))
                    goto refused;
                PUSH(s);
                break;
            }
            /* a string has a fixed length, and the length of an array is guarded; the length of another value, such as
               a string element that a plain-array read loads as a number and leaves at, is the interpreter's, on a
               path that may not run */
            if (a.k != V_STR && (a.k != V_ARR || !kj_length_ok(t->arrobj[a.r])))
                LEAVE(kj_fail(t, "a length that is not the one of an array or a string, at %d", pos));
            if (a.k == V_ARR)
                t->k.lengths |= (uint64_t)1 << a.r;
            uint16_t d = kj_reg(t);
            irop o = kj_op(IR_LEN, d, 0, 0);
            o.c = a.r;
            kj_emit(t, o);
            PUSH(kj_num(d));
            break;
        }
        case OP_put_array_el: {
            sv v = kj_value(t, POP()), i = POP(), a = POP();
            int plain = a.k == V_ARR && t->arr_type[a.r] == IRA_JSV;
            if (a.k != V_ARR || i.k != V_NUM || i.isbool || v.k != V_NUM || (plain && v.isbool))
                REFUSE(kj_fail(t, "an element write outside the subset, at %d", pos));
            /* a plain array takes a number where it holds one: a write past its end, or over another value, is the
               interpreter's */
            irop o = kj_op(plain ? IR_STOREJ : IR_STOREI, 0, i.r, v.r);
            o.c = a.r;
            if (plain)
                o.t = (uint32_t)kj_exit(t, f, pre, presp, pos, "an element write past the end, or over a value that is no number");
            kj_emit(t, o);
            break;
        }

        case OP_call_method: case OP_tail_call_method: {
            int n = get_u16(arg);
            if (sp < n + 2)
                REFUSE(kj_fail(t, "a call with a short stack, at %d", pos));
            sv *a = &st[sp - n];
            sv fnv = st[sp - n - 1];
            sv res;
            if (fnv.k == V_MATHFN) {
                if (kj_math(t, fnv.obj, a, n, &res))
                    goto refused;
            } else if (fnv.k == V_FILL && n == 1 && a[0].k == V_NUM) {
                irop o = kj_op(IR_FILL, 0, a[0].r, 0);
                o.c = fnv.r;
                switch (t->arr_type[fnv.r]) {
                case IRA_F32: o.fn = (void *)kj_fill_f32; break;
                case IRA_F64: o.fn = (void *)kj_fill_f64; break;
                case IRA_I32: case IRA_U32: o.fn = (void *)kj_fill_i32; break;
                case IRA_I16: case IRA_U16: o.fn = (void *)kj_fill_i16; break;
                case IRA_U8C: o.fn = (void *)kj_fill_u8c; break;
                default: o.fn = (void *)kj_fill_i8; break;
                }
                kj_emit(t, o);
                res = (sv){.k = V_ARR, .r = fnv.r};
            } else if (fnv.k == V_ENTRIES && n == 0) {
                /* an iterator of entries at the first element, which only a for-of loop takes */
                res = (sv){.k = V_ITER, .r = fnv.r, .cb = 1, .pairs = 1};
            } else if (fnv.k == V_CHARAT && (n == 0 || a[0].k == V_NUM)) {
                /* s.charCodeAt(i): the index truncated (a boolean is 0 or 1), 0 for NaN or none, NaN out of range */
                res = kj_num(kj_reg(t));
                irop o = kj_op(IR_CHAR, res.r, n ? a[0].r : kj_const(t, 0), kj_const(t, NAN));
                o.c = fnv.r;
                kj_emit(t, o);
            } else if (fnv.k == V_FUNC) {
                /* a function that a field holds, inlined as a call: `this` is the receiver; one that never returns
                   here makes the rest of this path dead */
                if ((dead = kj_inline(t, f, st, sp, pos, fnv, a, n, &st[sp - n - 2], &res)) < 0)
                    goto refused;
                if (dead)
                    break;
            } else {
                LEAVE(kj_fail(t, "a method call outside the subset, at %d", pos));
            }
            sp -= n + 2;
            if (dead)
                break;
            PUSH(res);
            if (op == OP_tail_call_method)
                goto do_return;
            break;
        }
        case OP_call: case OP_tail_call: case OP_call0: case OP_call1: case OP_call2: case OP_call3: {
            int n = (op == OP_call || op == OP_tail_call) ? get_u16(arg) : op - OP_call0;
            if (sp < n + 1)
                REFUSE(kj_fail(t, "a call with a short stack, at %d", pos));
            sv fnv = st[sp - n - 1];
            if (fnv.k != V_FUNC && fnv.k != V_CLOS)
                LEAVE(kj_fail(t, "a call of a value that is not a captured JS function or a closure, at %d", pos));
            sv res;
            /* a callee that never returns here makes the rest of this path dead */
            if ((dead = kj_inline(t, f, st, sp, pos, fnv, &st[sp - n], n, NULL, &res)) < 0)
                goto refused;
            sp -= n + 1;
            if (dead)
                break;
            PUSH(res);
            if (op == OP_tail_call)
                goto do_return;
            break;
        }
        case OP_return:
        do_return: {
            sv v = kj_value(t, POP());
            if (v.k == V_LIT && f->inl && (f->retlit < 0 || f->retlit == v.r)) {
                /* an inlined function that gives its caller one object literal: the caller reads its fields */
                f->retlit = v.r;
                f->ret_kinds |= 1 << KR_LIT;
                kj_ret_jump(t, f);
                dead = 1;
                break;
            }
            if (v.k != V_NUM)
                REFUSE(kj_fail(t, "a return of a value that is not a number or a boolean, at %d", pos));
            f->ret_kinds |= 1 << (v.isbool ? KR_BOOL : KR_NUM);
            if (f->inl) {
                kj_emit(t, kj_op(IR_MOV, f->ret, v.r, 0));
                kj_ret_jump(t, f);
            } else {
                kj_emit(t, kj_op(IR_RET, 0, v.r, 0));
            }
            dead = 1;
            break;
        }
        case OP_return_undef:
            f->ret_kinds |= 1 << KR_UNDEF;
            if (f->inl) {
                kj_ret_jump(t, f);
            } else {
                kj_emit(t, kj_op(IR_RET, 0, kj_const(t, NAN), 0));
            }
            dead = 1;
            break;
        default:
            LEAVE(kj_fail(t, "the opcode %s is outside the subset", op < OP_COUNT ? kj_opnames[op] : "?"));
        }
        pos = next;
        continue;
    refused:
        /* An operation outside the subset after a branch, so on a path that may not run: the code leaves for the
           interpreter there, with the stack before the op, and the rest of the path is dead. An exit that starts the
           call again is allowed only where nothing was written yet. */
        if (!t->leave || !t->nconds)
            return -1;
        t->leave = 0;
        t->kinds = 0;
        t->nops = nops;
        kj_free_exits(t->exits, nexits, t->nexits);
        t->nexits = nexits;
        irop leave = kj_op(IR_LEAVE, 0, 0, 0);
        leave.t = (uint32_t)kj_exit(t, f, pre, presp, pos, t->err);
        t->err[0] = 0;
        kj_emit(t, leave);
        dead = 1;
        pos += size;
    }
#undef REFUSE
#undef LEAVE
#undef PUSH
#undef POP
    return 0;
}

/* Translate fn, or closure clos when fn is NULL, into t, inlined into up when up is set. An inlined function (ret set)
   leaves its result in *ret; *ret_kind says what it returns. */
static int kj_translate(T *t, JSObject *fn, int clos, int src, F *up, sv *args, int argc, const sv *recv, int depth,
                        uint16_t *ret, int *ret_kind)
{
    JSFunctionBytecode *b = fn ? fn->u.func.function_bytecode : t->clos[clos].b;
    JSObject *in = t->in;
    JSFunctionBytecode *inb = t->inb;
    JSAtom inname = t->inname;
    t->in = depth ? fn : NULL;
    t->inb = depth ? b : NULL;
    t->inname = fn ? JS_ATOM_NULL : t->clos[clos].name;
    /* the code of a loop of a frame: args holds each variable of the frame, and argc counts its arguments */
    int region = !depth && t->sf;
    /* a small function, such as a bounds check, goes two levels deeper (as V8 inlines small functions past its
       budget); on a path that may not run, a call too deep becomes an exit: nothing of it was translated yet */
    int early = 0;
    if (depth > KJ_MAX_DEPTH && (depth > KJ_MAX_DEPTH + 2 || b->byte_code_len > KJ_SMALL_BYTECODE)) {
        t->leave = 1;
        early = kj_fail(t, "inlining deeper than %d", KJ_MAX_DEPTH);
    } else if (b->func_kind != JS_FUNC_NORMAL && !region) {
        early = kj_fail(t, "a generator or async function");
    } else if (b->var_count > KJ_MAX_LOCALS || argc > KJ_MAX_PARAMS || b->arg_count > KJ_MAX_PARAMS) {
        early = kj_fail(t, "too many locals or parameters");
    }
    if (early) {
        t->in = in;
        t->inb = inb;
        t->inname = inname;
        return early;
    }
    int len = b->byte_code_len;
    F f;
    memset(&f, 0, sizeof f);
    f.recv = recv ? *recv : (sv){.k = V_NONE, .none = NONE_UNKNOWN};
    f.retlit = -1;
    f.opaque = -1;
    f.b = b;
    f.clos = fn ? -1 : clos;
    f.var_refs = fn ? fn->u.func.var_refs : NULL;
    f.src = src;
    f.up = up;
    f.depth = depth;
    /* A missing argument is undefined. A local has no value before its first write. */
    f.nargs = argc > b->arg_count ? argc : b->arg_count;
    f.nvars = f.nargs + b->var_count;
    f.var = ir_must(malloc(f.nvars * sizeof(sv) + 1));
    f.home = ir_must(calloc(f.nvars + 1, sizeof(uint16_t)));
    f.uhome = ir_must(calloc(f.nvars + 1, sizeof(uint16_t)));
    f.region = region;
    for (int i = 0; i < f.nvars; i++) {
        f.var[i] = region || i < argc ? args[i] : (sv){.k = i < f.nargs ? V_UNDEF : V_NONE};
        f.home[i] = f.var[i].k == V_NUM ? f.var[i].r : kj_reg(t);
        if (kj_wide(t, &f, i)) {
            /* a var is undefined before its first write */
            f.uhome[i] = kj_reg(t);
            kj_emit(t, kj_op(IR_MOV, f.home[i], kj_const(t, NAN), 0));
            kj_emit(t, kj_op(IR_MOV, f.uhome[i], kj_const(t, 1), 0));
            f.var[i] = (sv){.k = V_NUM, .r = f.home[i], .orundef = 1, .ur = f.uhome[i]};
        }
    }
    /* A written parameter gets a register of its own: the caller may pass the register of one of its locals. So does a
       parameter that a closure captures, which the closure may write. */
    uint8_t written[KJ_MAX_PARAMS] = {0};
    for (int pos = 0; pos < len; pos += short_opcode_info(b->byte_code_buf[pos]).size) {
        int i;
        if ((kj_access(b->byte_code_buf, pos, f.nargs, &i) & KA_WRITE) && i < f.nargs)
            written[i] = 1;
    }
    for (int i = 0; i < f.nargs; i++)
        written[i] |= kj_captured(b, f.nargs, i);
    for (int i = 0; i < f.nargs && !region; i++)
        if (written[i] && f.var[i].k == V_NUM) {
            f.home[i] = kj_reg(t);
            kj_emit(t, kj_op(IR_MOV, f.home[i], f.var[i].r, 0));
            f.var[i].r = f.home[i];
        }
    f.posmap = ir_must(malloc((len + 1) * sizeof(int)));
    for (int i = 0; i <= len; i++)
        f.posmap[i] = -1;
    f.snap = ir_must(calloc(len + 1, sizeof(kstate *)));
    f.head = ir_must(calloc(len + 1, 1));
    f.loop_end = ir_must(calloc(len + 1, sizeof(int)));
    f.loop_start = ir_must(calloc(len + 1, sizeof(int)));
    const uint8_t *code = b->byte_code_buf;
    for (int pos = 0; pos < len; pos += short_opcode_info(code[pos]).size) {
        int target = kj_target(code, pos);
        if (target >= 0 && target <= pos) {
            f.head[target] = 1;
            f.loop_start[target] = target;
            f.loop_end[target] = pos;
        }
    }
    /* A for-of loop, `for_of_start; goto step; body: ...; step: for_of_next; if_false body`, enters at its step, which
       the body falls into: a loop head too, from the body to the jump back. */
    for (int pos = 0; pos < len; pos += short_opcode_info(code[pos]).size) {
        int next = pos + short_opcode_info(code[pos]).size, step = code[pos] == OP_for_of_start ? kj_target(code, next) : -1;
        if (step > next && step < len && code[step] == OP_for_of_next) {
            int jump = step + short_opcode_info(code[step]).size, body = kj_target(code, jump);
            if ((code[jump] == OP_if_false || code[jump] == OP_if_false8) && body > next && body < step) {
                f.head[step] = 1;
                f.loop_start[step] = body;
                f.loop_end[step] = jump;
            }
        }
    }
    if (ret) {
        f.inl = 1;
        f.ret = kj_reg(t);
    }
    f.lo = region ? t->head : 0;
    f.hi = region ? f.loop_end[t->head] : 0;
    int r = region && !f.head[t->head] ? kj_fail(t, "no loop head at %d", t->head) : kj_body(t, &f);
    if (r == 0) {
        for (int i = 0; i < f.npatches; i++) {
            int target = f.posmap[f.patches[i].pos];
            if (target < 0)
                r = kj_fail(t, "a jump to %d that the translation never reached", f.patches[i].pos);
            t->ops[f.patches[i].op].t = (uint32_t)target;
        }
        for (int i = 0; i < f.nrets; i++)
            t->ops[f.rets[i]].t = (uint32_t)t->nops;
        if (f.ret_kinds & (f.ret_kinds - 1))
            r = kj_fail(t, "a function that returns values of two kinds: a number, a boolean, or undefined");
        if (ret)
            *ret = f.retlit >= 0 ? (uint16_t)f.retlit : f.ret;
        *ret_kind = f.ret_kinds ? __builtin_ctz(f.ret_kinds) : KR_NONE;
    }
    for (int i = 0; i <= len; i++)
        free(f.snap[i]);
    free(f.snap);
    free(f.var);
    free(f.home);
    free(f.uhome);
    free(f.head);
    free(f.loop_end);
    free(f.loop_start);
    free(f.posmap);
    free(f.patches);
    free(f.rets);
    t->in = in;
    t->inb = inb;
    t->inname = inname;
    return r;
}

/* A decision of the JIT about the code of the function fo, or of its loop at `head` (-1: none): a line of the log,
   `kvik jit: <what> <name> (<file>:<line>): [the loop at line <n>: ]<details>`, and a verdict of fo in the report. */
__attribute__((format(printf, 5, 6))) static void kj_say(JSContext *ctx, JSObject *fo, int head,
                                                         const char *what, const char *fmt, ...)
{
    char where[320], details[256];
    kj_where(ctx, fo, where, sizeof where);
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(details, sizeof details, fmt, ap);
    va_end(ap);
    int col, line = head < 0 ? 0 : find_line_num(ctx, fo->u.func.function_bytecode, (uint32_t)head, &col);
    if (kj_log && line)
        fprintf(stderr, "kvik jit: %s %s: the loop at line %d: %s\n", what, where, line, details);
    else if (kj_log)
        fprintf(stderr, "kvik jit: %s %s: %s\n", what, where, details);
    if (kj_report)
        kj_report_verdict(where, line, what, details);
}

/* Whether op o takes exit 0, which runs the call again from the start, when it leaves. */
static int kj_exit0(const irop *o)
{
    return (o->kind == IR_LEAVE || o->kind == IR_LOADJ || o->kind == IR_STOREJ) && !o->t;
}

/* Whether exit 0 can follow a store to an array or a fill on some path: the ops that may follow a write, by a forward
   pass to a fixpoint over the jumps. */
static int kj_bail_after_write(T *t)
{
    uint8_t *after = ir_must(calloc(t->nops + 1, 1));
    int found = 0;
    for (int changed = 1; changed && !found;) {
        changed = 0;
        for (int k = 0; k < t->nops; k++) {
            irop *o = &t->ops[k];
            int written = after[k] || o->kind == IR_STOREI || o->kind == IR_STOREJ || o->kind == IR_FILL;
            if (after[k] && kj_exit0(o))
                found = 1;
            if (!written)
                continue;
            int next = o->kind != IR_JMP && o->kind != IR_RET && o->kind != IR_LEAVE;
            int jump = o->kind == IR_JMP || o->kind == IR_JFALSE || o->kind == IR_JNOT;
            if (next && !after[k + 1])
                after[k + 1] = changed = 1;
            if (jump && !after[o->t])
                after[o->t] = changed = 1;
        }
    }
    free(after);
    return found;
}

/* Whether the code has exit 0, which runs the call again. */
static int kj_bail(T *t)
{
    for (int k = 0; k < t->nops; k++)
        if (kj_exit0(&t->ops[k]))
            return 1;
    return 0;
}

/* Whether some path from the start, which does not pass op avoid, reaches a return, a jump back to the head of the code
   of a loop (op 0), or an exit (IR_LEAVE) too when exits is set. */
static int kj_reaches(T *t, int avoid, int exits)
{
    uint8_t *seen = ir_must(calloc(t->nops + 1, 1));
    int *todo = ir_must(malloc((t->nops + 1) * sizeof(int)));
    int n = 0, found = 0;
    todo[n++] = 0;
    seen[0] = 1;
    while (n && !found) {
        int k = todo[--n];
        if (k == avoid)
            continue;
        uint32_t kind = t->ops[k].kind;
        int jump = kind == IR_JMP || kind == IR_JFALSE || kind == IR_JNOT;
        found = kind == IR_RET || (exits && kind == IR_LEAVE) || (t->sf && jump && t->ops[k].t == 0);
        if (kind == IR_LEAVE || kind == IR_RET)
            continue;
        int succ[2] = {kind == IR_JMP ? -1 : k + 1,
                       kind == IR_JMP || kind == IR_JFALSE || kind == IR_JNOT ? (int)t->ops[k].t : -1};
        for (int i = 0; i < 2; i++)
            if (succ[i] >= 0 && succ[i] < t->nops && !seen[succ[i]]) {
                seen[succ[i]] = 1;
                todo[n++] = succ[i];
            }
    }
    free(seen);
    free(todo);
    return found;
}

/* Why each path from the start leaves, when no path returns, into out: the reason of the first exit that no path can go
   around to a return or to another exit, else those of the first three exits. */
static void kj_always(T *t, char *out, size_t size)
{
    for (int k = 0; k < t->nops; k++)
        if (t->ops[k].kind == IR_LEAVE && t->exits[t->ops[k].t].why && !kj_reaches(t, k, 1)) {
            snprintf(out, size, "%s", t->exits[t->ops[k].t].why);
            return;
        }
    snprintf(out, size, "the operation outside the subset always runs");
    for (int k = 0, n = 0; k < t->nops && n < 3; k++) {
        const char *why = t->ops[k].kind == IR_LEAVE ? t->exits[t->ops[k].t].why : NULL;
        if (!why || strstr(out, why))
            continue;
        size_t used = n ? strlen(out) : 0;
        snprintf(out + used, size - used, "%s%s", n ? "; " : "", why);
        n++;
    }
}

/* The variables of b, with nargs arguments, that its ops from lo to hi read or write: used[i] is 1. */
static void kj_mentions(JSFunctionBytecode *b, int nargs, int lo, int hi, uint8_t *used)
{
    const uint8_t *code = b->byte_code_buf;
    for (int pos = lo; pos <= hi; pos += short_opcode_info(code[pos]).size) {
        int v;
        if (kj_access(code, pos, nargs, &v))
            used[v] = used[v + (code[pos] == OP_get_loc0_loc1)] = 1;
    }
}

/* A copy of the n bytes at p. */
static void *kj_copy(const void *p, size_t n)
{
    return memcpy(ir_must(malloc(n + 1)), p, n);
}

/* Compile `p` for the arguments of this call, or with sf set, its loop at `head` for the variables of its frame sf,
   which the interpreter runs. On failure, *err says why. */
static kjfunc *kj_compile_once(JSContext *ctx, JSObject *p, int argc, JSValueConst *argv, JSStackFrame *sf, int head,
                               char *err, size_t errn, int *kinds, kwide *wide)
{
    JSFunctionBytecode *b = p->u.func.function_bytecode;
    int nin = sf ? sf->arg_count + b->var_count : b->arg_count;
    sv *args = ir_must(malloc(nin * sizeof(sv) + 1));
    uint8_t *used = ir_must(calloc(nin + 1, 1));
    kjfunc *k = NULL;
    T t;
    memset(&t, 0, sizeof t);
    t.ctx = ctx;
    t.wide = *wide;
    t.wide.again = 0;
    t.sf = sf;
    t.head = head;
    t.vcap = ir_must(calloc(nin + 1, 1));
    t.k.nins = nin;
    t.k.ins = ir_must(calloc(nin + 1, sizeof(kin)));
    t.capexits = 16;
    t.exits = ir_must(malloc(t.capexits * sizeof(kexit)));
    t.exits[t.nexits++] = (kexit){0};
    if (b->arg_count > KJ_MAX_PARAMS || (sf && (sf->arg_count > KJ_MAX_PARAMS || b->var_count > KJ_MAX_LOCALS))) {
        kj_fail(&t, "too many locals or parameters");
        goto out;
    }
    if (sf) {
        /* the loop ends at the last jump back to its head */
        int hi = -1;
        for (int pos = head; pos < b->byte_code_len; pos += short_opcode_info(b->byte_code_buf[pos]).size)
            if (kj_target(b->byte_code_buf, pos) == head)
                hi = pos;
        kj_mentions(b, sf->arg_count, head, hi, used);
    }
    /* the frame, for kj_dead */
    F frame = {.b = b, .nargs = sf ? sf->arg_count : 0, .opaque = -1};
    for (int i = 0; i < nin; i++) {
        /* a missing argument is undefined, as an explicit one is */
        JSValue *cell = sf ? kj_frame_cell(sf, i) : i < argc ? (JSValue *)&argv[i] : NULL;
        JSValueConst v = cell ? *cell : JS_UNDEFINED;
        JSObject *o = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
        kin *in = &t.k.ins[i];
        double d;
        int got;
        /* a number default: calls with and without the argument share the code */
        in->dflt = !sf && (JS_IsUndefined(v) || kj_number(v, &d)) && kj_default(b, i, &in->value);
        if (sf && (!used[i] || kj_captured(b, sf->arg_count, i))) {
            /* a variable that the loop leaves alone, or one that a closure shares, read and written through its cell */
            t.vcap[i] = used[i];
            args[i] = (sv){.k = V_KEEP, .r = (uint16_t)i};
        } else if (sf && kj_dead(&frame, head, i)) {
            /* a variable that the code writes before it reads it, as a const in the body: any value at entry */
            args[i] = (sv){.k = V_NONE, .none = NONE_UNKNOWN};
        } else if (JS_IsUndefined(v) && !in->dflt) {
            args[i] = (sv){.k = V_UNDEF};
        } else if (sf && JS_IsNull(v)) {
            args[i] = (sv){.k = V_NULL};
        } else if (sf && JS_IsUninitialized(v)) {
            args[i] = (sv){.k = V_NONE, .none = NONE_UNINIT};
        } else if (in->dflt) {
            args[i] = kj_num(kj_reg(&t));
            t.livein[args[i].r] = 1;
        } else if (o && o->class_id == JS_CLASS_BYTECODE_FUNCTION) {
            /* a function: inlined at its calls, as a captured one is, with a guard on its code at each entry */
            int c = kj_capture(&t, KC_IN, i, cell);
            if (c < 0)
                goto out;
            args[i] = (sv){.k = V_FUNC, .r = (uint16_t)c, .obj = o};
        } else if ((got = kj_input(&t, v, &args[i])) < 0) {
            goto out;
        } else if (got) {
        } else if (sf) {
            /* a value outside the subset: reading it leaves */
            args[i] = (sv){.k = V_KEEP, .r = (uint16_t)i};
        } else {
            t.kinds = 1;
            kj_fail(&t, "argument %d is %s", i, kj_kind(v));
            goto out;
        }
        in->kind = args[i].k == V_NONE && args[i].none == NONE_UNKNOWN ? V_KEEP : (uint8_t)args[i].k;
        in->isbool = args[i].isbool;
        in->r = args[i].r;
    }
    if (kj_translate(&t, p, -1, -1, NULL, args, sf ? sf->arg_count : nin, NULL, 0, NULL, &t.k.ret))
        goto out;
    /* Exit 0 runs the call again in the interpreter: only exact where no array was written yet on any path. In the code
       of a loop it would throw away the iterations since the entry, and enter again at the next jump back. */
    if (sf && kj_bail(&t)) {
        kj_fail(&t, "an exit with a value that the interpreter cannot take");
        goto out;
    }
    if (kj_bail_after_write(&t)) {
        kj_fail(&t, "a bail after a write to an array, with a value that the interpreter cannot take");
        goto out;
    }
    /* some path returns, or goes around the loop, without an exit: else the code would leave at every entry */
    if (!kj_reaches(&t, -1, 0)) {
        char why[400];
        kj_always(&t, why, sizeof why);
        kj_fail(&t, "a bail on every path: %s", why);
        goto out;
    }
    int loop = 0;
    for (int i = 0; i < t.nops; i++) {
        uint32_t kd = t.ops[i].kind;
        if ((kd == IR_JMP || kd == IR_JNOT || kd == IR_JFALSE) && t.ops[i].t <= (uint32_t)i)
            loop = 1;
    }
    if (!loop && t.nops < kj_min_ops) {
        kj_fail(&t, "%d ops and no loop: too small to pay for the entry of compiled code", t.nops);
        goto out;
    }
    size_t size = 0;
    irfn fn = NULL;
    irexit *exits = ir_must(calloc(t.nexits + 1, sizeof(irexit)));
    for (int i = 0; i < t.nexits; i++)
        exits[i] = t.exits[i].regs;
    int made = kj_codegen(t.ops, t.nops, t.nregs, t.livein, t.arr_type, exits, &fn, &size);
    free(exits);
    if (made == IR_NO_EXEC) {
        atomic_store(&kj_no_memory, 1);
        kj_fail(&t, "no executable memory: the JIT stops");
        goto out;
    }
    if (atomic_fetch_add(&kj_code_bytes, size) + size > KJ_CODE_BUDGET) {
        atomic_fetch_sub(&kj_code_bytes, size);
        kj_free_code(fn);
        kj_free_unused();
        kj_fail(&t, "the machine code of all functions reached its budget");
        goto out;
    }

    k = ir_must(malloc(sizeof *k));
    *k = t.k;
    for (int i = 0; i < t.nops; i++)
        if (t.ops[i].kind == IR_STOREI || t.ops[i].kind == IR_STOREJ || t.ops[i].kind == IR_FILL)
            k->written |= (uint64_t)1 << t.ops[i].c;
    /* A slot that takes the array of another (IR_ASET) needs the checks of both: each entry checks the arrays that it
       takes, so each one that may reach a slot. */
    for (int changed = 1; changed;) {
        changed = 0;
        for (int i = 0; i < t.nops; i++) {
            if (t.ops[i].kind != IR_ASET)
                continue;
            uint64_t both = (uint64_t)1 << t.ops[i].a | (uint64_t)1 << t.ops[i].c;
            uint64_t *masks[] = {&k->written, &k->fills, &k->lengths, &k->iters, &k->pairs};
            for (int m = 0; m < 5; m++)
                if ((*masks[m] & both) && (*masks[m] & both) != both) {
                    *masks[m] |= both;
                    changed = 1;
                }
        }
    }
    k->fn = fn;
    k->code_size = size;
    k->ctx = ctx;
    k->b = b;
    k->head = sf ? head : -1;
    k->nargs = sf ? sf->arg_count : 0;
    if (k->fills)
        JS_DupAtom(ctx, k->fill);
    if (k->pairs)
        JS_DupAtom(ctx, k->entries);
    for (int s = 0; s < t.narr; s++)
        if (k->recs[s])
            js_dup_shape(k->recs[s]);
    k->caps = kj_copy(t.caps, t.ncaps * sizeof(kcap));
    k->ncaps = t.ncaps;
    k->cap_writes = 0;
    for (int i = 0; i < t.ncaps; i++)
        k->cap_writes |= t.caps[i].written;
    k->exits = t.exits;
    k->nexits = t.nexits;
    k->lits = kj_copy(t.lits, t.nlits * sizeof(klit));
    for (int i = 0; i < t.nclos; i++) {
        k->clos[i] = t.clos[i].b;
        k->clos_names[i] = t.clos[i].name;
    }
    t.exits = NULL;
    t.nexits = 0;
    k->props = kj_copy(t.props, t.nprops * sizeof(kprop));
    k->nprops = t.nprops;

    /* The code holds the bytecode it inlined and the objects its guards expect, so no other takes their address. */
    k->refs = ir_must(malloc((t.ncaps + t.nprops + t.narr) * sizeof(JSValue) + 1));
    k->nrefs = 0;
    for (int s = 0; s < t.narr; s++)
        if (t.texts[s] || (t.k.pinned >> s & 1))
            k->refs[k->nrefs++] = js_dup(JS_MKPTR(JS_TAG_STRING, t.texts[s] ? t.texts[s] : t.k.pins[s]));
    for (int i = 0; i < t.ncaps; i++)
        if (t.caps[i].kind == V_FUNC)
            k->refs[k->nrefs++] = JS_DupValue(ctx, JS_MKPTR(JS_TAG_FUNCTION_BYTECODE, t.caps[i].b));
    for (int i = 0; i < t.nprops; i++)
        if (t.props[i].expect)
            k->refs[k->nrefs++] = JS_DupValue(ctx, JS_MKPTR(JS_TAG_OBJECT, t.props[i].expect));

    /* Each object's shape is held, so QuickJS clones it before a change: the slots of the fields stay where they are. */
    k->nobjs = t.nobjs;
    k->shapes = ir_must(malloc(t.nobjs * sizeof(JSShape *) + 1));
    for (int i = 0; i < t.nobjs; i++)
        k->shapes[i] = js_dup_shape(t.objs[i]->shape);
    k->nfields = t.nfields;
    k->fields = kj_copy(t.fields, t.nfields * sizeof(kfield));
    k->norder = t.norder;
    k->order = kj_copy(t.order, t.norder * sizeof(uint16_t));
    k->writes = 0;
    for (int i = 0; i < t.nfields; i++)
        if (t.fields[i].written)
            k->writes |= 1u << t.fields[i].obj;

    k->env = (irenv){.regs = ir_must(calloc(t.nregs + IR_SAVE_SLOTS, sizeof(double))),
                     .owner = k,
                     .counter = &ctx->interrupt_counter,
                     .poll = kj_poll};
    for (int i = 0; i < t.nregs; i++)
        if (t.livein[i] == 2)
            k->env.regs[i] = t.constv[i];
    /* The string constants, which no entry takes: their slots stay as set here. */
    for (int s = 0; s < t.narr; s++)
        if (t.texts[s]) {
            JSString *p = t.texts[s];
            k->env.arrays[s] = (irarr){p->is_wide_char ? (float *)str16(p) : (float *)str8(p), p->len};
            k->strs[s] = p;
        }
    if (kj_log || kj_report)
        kj_say(ctx, p, sf ? head : -1, "compiled", "%d ops, %d registers, %d captures, %zu bytes", t.nops, t.nregs,
               t.ncaps, size);
out:
    if (!k) {
        snprintf(err, errn, "%s", t.err);
        free(t.k.ins);
    }
    *kinds = t.kinds;
    *wide = t.wide;
    free(args);
    free(used);
    free(t.vcap);
    kj_free_exits(t.exits, 0, t.nexits);
    free(t.exits);
    free(t.ops);
    free(t.livein);
    free(t.constv);
    free(t.consts);
    return k;
}

/* Compile the function of p for a call (sf NULL) or the loop at head of frame sf: the translation runs again for each
   local that a jump back finds undefined and a number (kwide). */
static kjfunc *kj_compile(JSContext *ctx, JSObject *p, int argc, JSValueConst *argv, JSStackFrame *sf, int head,
                          char *err, size_t errn, int *kinds)
{
    kwide wide = {0};
    kjfunc *k;
    do
        k = kj_compile_once(ctx, p, argc, argv, sf, head, err, errn, kinds, &wide);
    while (!k && wide.again);
    return k;
}

/* A property guard, looked up at each entry: an address of a shape could be the one of a shape freed since. */
static int kj_prop_ok(const kprop *g)
{
    JSProperty *pr;
    JSShapeProperty *prs = find_own_property(&pr, g->obj, g->atom);
    if (!g->expect)
        return !prs;
    return prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_NORMAL && JS_VALUE_GET_TAG(pr->u.value) == JS_TAG_OBJECT &&
           JS_VALUE_GET_OBJ(pr->u.value) == g->expect;
}

/* Array slot s takes v when v is a typed array of the class that the code was compiled for. */
static int kj_take_array(kjfunc *k, int s, JSValueConst v)
{
    if (JS_VALUE_GET_TAG(v) != JS_TAG_OBJECT || JS_VALUE_GET_OBJ(v)->class_id != k->arr_cls[s])
        return 0;
    JSObject *a = JS_VALUE_GET_OBJ(v);
    /* a plain array that left its fast form has holes or a length past its elements */
    if (a->class_id == JS_CLASS_ARRAY && !a->fast_array)
        return 0;
    /* the interpreter ignores a store to an immutable buffer, and fill throws; a plain array with a read-only element
       leaves its fast form */
    if ((k->written >> s & 1) && a->class_id != JS_CLASS_ARRAY && typed_array_is_immutable(a))
        return 0;
    float *elements = a->class_id == JS_CLASS_ARRAY ? (float *)a->u.array.u.values : a->u.array.u.float_ptr;
    k->env.arrays[s] = (irarr){elements, a->u.array.count, a};
    return 1;
}

/* Array slot s takes v when v is a flat string with the code units that the code was compiled for: 8 or 16 bits. */
static int kj_take_string(kjfunc *k, int s, JSValueConst v)
{
    if (JS_VALUE_GET_TAG(v) != JS_TAG_STRING)
        return 0;
    JSString *p = JS_VALUE_GET_STRING(v);
    if (k->arr_cls[s] != (p->is_wide_char ? KJ_CLS_STR16 : KJ_CLS_STR8))
        return 0;
    /* a pinned slot: the string that the code compared, by content, so an equal string from elsewhere holds too */
    if ((k->pinned >> s & 1) && p != k->pins[s] && !js_string_eq(p, k->pins[s]))
        return 0;
    k->env.arrays[s] = (irarr){p->is_wide_char ? (float *)str16(p) : (float *)str8(p), p->len};
    k->strs[s] = p;
    return 1;
}

/* Record slot s takes v when v is a plain object of the held shape, and none whose fields the code writes in registers,
   which a read of the slot would not see. */
static int kj_take_record(kjfunc *k, int s, JSValueConst v)
{
    JSObject *p = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
    if (!p || p->class_id != JS_CLASS_OBJECT || p->shape != k->recs[s])
        return 0;
    for (uint32_t w = k->writes; w; w &= w - 1)
        if (k->objs[__builtin_ctz(w)] == p)
            return 0;
    k->env.arrays[s] = (irarr){(float *)p->prop, (size_t)p->shape->prop_count, p};
    return 1;
}

/* IR_LOADA: array slot d takes element i of the plain array of slot s, with the checks of an entry. Returns 1, or 0 when
   it is no array, string, or record of the kind of d, or i is no element. */
static intptr_t kj_load_array(irenv *env, intptr_t d, intptr_t s, double i)
{
    kjfunc *k = env->owner;
    const irarr *a = &env->arrays[s];
    if (!(i >= 0 && i < (double)a->len) || i != (double)(size_t)i)
        return 0;
    JSValue v = ((JSValue *)a->ptr)[(size_t)i];
    if (k->arr_cls[d] == KJ_CLS_STR8 || k->arr_cls[d] == KJ_CLS_STR16)
        return kj_take_string(k, (int)d, v);
    if (k->arr_cls[d] == JS_CLASS_OBJECT)
        return kj_take_record(k, (int)d, v);
    if (!kj_take_array(k, (int)d, v))
        return 0;
    JSObject *p = JS_VALUE_GET_OBJ(v);
    return (!(k->fills >> d & 1) || kj_fill_ok(p, k->fill)) && (!(k->lengths >> d & 1) || kj_length_ok(p)) &&
           (!(k->iters >> d & 1) || kj_array_iter_ok(k->ctx, p)) &&
           (!(k->pairs >> d & 1) || kj_entries_ok(k->ctx, p, k->entries));
}

/* Object id takes v: a plain object of the held shape, and the one that the other sources of id give. */
static int kj_take_object(kjfunc *k, int id, JSValueConst v)
{
    JSObject *o = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
    if (!o || o->class_id != JS_CLASS_OBJECT || o->shape != k->shapes[id] || (k->objs[id] && k->objs[id] != o))
        return 0;
    k->objs[id] = o;
    return 1;
}

/* A number, or a boolean when isbool, into *d. */
static int kj_take_num(JSValueConst v, int isbool, double *d)
{
    if (!isbool)
        return kj_number(v, d);
    if (JS_VALUE_GET_TAG(v) != JS_TAG_BOOL)
        return 0;
    *d = JS_VALUE_GET_BOOL(v);
    return 1;
}

/* d as the interpreter stores it: a number, or a boolean when isbool. */
static JSValue kj_box(JSContext *ctx, int isbool, double d)
{
    return isbool ? JS_NewBool(ctx, d != 0) : js_number(d);
}

/* Whether an entry takes v for a value of `kind` (a vkind) into r, a register, an array slot, or an object. V_FUNC: its
   capture checks it; V_KEEP: any value. */
static int kj_take(kjfunc *k, int kind, int isbool, int r, JSValueConst v)
{
    switch (kind) {
    case V_NUM: return kj_take_num(v, isbool, &k->env.regs[r]);
    case V_ARR: return kj_take_array(k, r, v);
    case V_STR: return kj_take_string(k, r, v);
    case V_OBJ: return kj_take_object(k, r, v);
    case V_NULL: return JS_IsNull(v);
    case V_NONE: return JS_IsUninitialized(v);
    case V_FUNC: case V_KEEP: return 1;
    default: return JS_IsUndefined(v);
    }
}

/* Run the compiled code of the function p when the guards hold, for a call with its arguments, or for a loop with the
   variables of its frame k->frame: IR_OK, IR_STOP, or IR_BAIL, or -1 when a guard failed. */
static int kj_enter(kjfunc *k, JSObject *p, int argc, JSValueConst *argv)
{
    double *regs = k->env.regs;
    JSObject **objs = k->objs;
    JSValue **cells = k->cells;
    JSStackFrame *sf = k->frame;
    memset(objs, 0, sizeof k->objs);
    if (sf && sf->arg_count != k->nargs)
        return -1;
    for (int i = 0; i < k->nins; i++) {
        kin *in = &k->ins[i];
        JSValueConst v = sf ? *kj_frame_cell(sf, i) : i < argc ? argv[i] : JS_UNDEFINED;
        if (JS_IsUndefined(v) && in->dflt) {
            regs[in->r] = in->value;
            continue;
        }
        if (!kj_take(k, in->kind, in->isbool, in->r, v))
            return -1;
    }
    /* The captures and fields, in the order of the translation: an object comes before its fields, and a function
       before the captures of its body. */
    JSVarRef **srcs[KJ_MAX_CAPS];
    for (int n = 0; n < k->norder; n++) {
        int i = k->order[n] & ~KJ_FIELD_BIT;
        if (k->order[n] & KJ_FIELD_BIT) {
            kfield *f = &k->fields[i];
            if (!kj_take(k, f->kind, f->isbool, f->r, objs[f->obj]->prop[f->slot].u.value))
                return -1;
            continue;
        }
        kcap *c = &k->caps[i];
        if (c->src == KC_IN) {
            if (!sf && c->idx >= argc)
                return -1;
            cells[i] = sf ? kj_frame_cell(sf, c->idx) : (JSValue *)&argv[c->idx];
        } else if (c->src == KC_FIELD) {
            kfield *f = &k->fields[c->idx];
            cells[i] = &objs[f->obj]->prop[f->slot].u.value;
        } else {
            cells[i] = (c->src < 0 ? p->u.func.var_refs : srcs[c->src])[c->idx]->pvalue;
        }
        JSValue v = *cells[i];
        if (c->same >= 0) {
            if (cells[i] != cells[c->same])
                return -1;
        } else if (c->kind != V_FUNC) {
            if (!kj_take(k, c->kind, c->isbool, c->r, v))
                return -1;
        } else {
            /* Any closure of the inlined code: its captures are read through its own var_refs. */
            JSObject *fo = JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(v) : NULL;
            if (!fo || fo->class_id != JS_CLASS_BYTECODE_FUNCTION || fo->u.func.function_bytecode != c->b)
                return -1;
            srcs[i] = fo->u.func.var_refs;
        }
    }
    /* A captured variable that the code writes is none of its other captured variables, which would not see the writes. */
    for (int i = 0; k->cap_writes && i < k->ncaps; i++)
        for (int j = 0; k->caps[i].written && j < k->ncaps; j++)
            if (j != i && k->caps[j].same != i && cells[j] == cells[i])
                return -1;
    /* An object whose fields the code writes is none of its other objects: their fields would not see the writes. */
    for (uint32_t w = k->writes; w; w &= w - 1)
        for (int i = 0; i < k->nobjs; i++)
            if (i != __builtin_ctz(w) && objs[i] == objs[__builtin_ctz(w)])
                return -1;
    if (k->iterates && !kj_iter_ok(k->ctx))
        return -1;
    /* a temporary slot holds an array of another slot, which the same checks cover */
    for (uint64_t m = k->iters & ~k->temps; m; m &= m - 1)
        if (!kj_array_iter_ok(k->ctx, k->env.arrays[__builtin_ctzll(m)].obj))
            return -1;
    for (uint64_t m = (k->fills | k->lengths | k->pairs) & ~k->temps; m; m &= m - 1) {
        int s = __builtin_ctzll(m);
        if ((k->fills >> s & 1) && !kj_fill_ok(k->env.arrays[s].obj, k->fill))
            return -1;
        if ((k->lengths >> s & 1) && !kj_length_ok(k->env.arrays[s].obj))
            return -1;
        if ((k->pairs >> s & 1) && !kj_entries_ok(k->ctx, k->env.arrays[s].obj, k->entries))
            return -1;
    }
    for (int i = 0; i < k->nprops; i++)
        if (!kj_prop_ok(&k->props[i]))
            return -1;
    kj_running = p;
    int status = k->fn(&k->env);
    kj_running = NULL;
    /* exit 0: the interpreter runs the call again, and the fields and captures that the code wrote wait in registers */
    if (status == IR_BAIL && !k->env.exit)
        return status;
    /* The fields and captured variables that the code wrote, stored as the interpreter stores them; after an interrupt
       or an exit too, which come after the writes */
    for (int i = 0; k->writes && i < k->nfields; i++) {
        kfield *f = &k->fields[i];
        if (f->written)
            set_value(k->ctx, &objs[f->obj]->prop[f->slot].u.value,
                      kj_box(k->ctx, f->isbool, regs[f->r]));
    }
    for (int i = 0; k->cap_writes && i < k->ncaps; i++) {
        kcap *c = &k->caps[i];
        if (c->written && c->kind == V_NUM)
            set_value(k->ctx, cells[i], kj_box(k->ctx, c->isbool, regs[c->r]));
    }
    return status;
}

/* The captured variables that the code wrote an array to take the array of their slot, after the frames of an exit
   took their values: an array that a variable lets go may be the value of a frame. Each new value is held before an
   old one goes, which a swap of two variables needs. */
static void kj_put_arrays(kjfunc *k)
{
    JSValue v[KJ_MAX_CAPS];
    for (int i = 0; k->cap_writes && i < k->ncaps; i++)
        if (k->caps[i].written && k->caps[i].kind == V_ARR)
            v[i] = js_dup(JS_MKPTR(JS_TAG_OBJECT, k->env.arrays[k->caps[i].r].obj));
    for (int i = 0; k->cap_writes && i < k->ncaps; i++)
        if (k->caps[i].written && k->caps[i].kind == V_ARR)
            set_value(k->ctx, k->cells[i], v[i]);
}

/* Free compiled code k. */
static void kj_free(JSRuntime *rt, kjfunc *k)
{
    kj_free_code(k->fn);
    atomic_fetch_sub(&kj_code_bytes, k->code_size);
    if (kj_report) {
        pthread_mutex_lock(&kj_report_lock);
        kj_report_code(-(ptrdiff_t)k->code_size);
        pthread_mutex_unlock(&kj_report_lock);
    }
    for (int i = 0; i < k->nrefs; i++)
        JS_FreeValueRT(rt, k->refs[i]);
    if (k->fills)
        JS_FreeAtomRT(rt, k->fill);
    if (k->pairs)
        JS_FreeAtomRT(rt, k->entries);
    for (int s = 0; s < KJ_MAX_ARRAYS; s++)
        if (k->recs[s])
            js_free_shape(rt, k->recs[s]);
    for (int i = 0; i < k->nobjs; i++)
        js_free_shape(rt, k->shapes[i]);
    free(k->shapes);
    free(k->fields);
    free(k->order);
    free(k->refs);
    free(k->caps);
    free(k->props);
    free(k->lits);
    kj_free_exits(k->exits, 0, k->nexits);
    free(k->exits);
    free(k->env.regs);
    free(k->ins);
    free(k);
}

/* Free the compiled code of b, and of its loops. */
static void kvik_jit_free(JSRuntime *rt, JSFunctionBytecode *b)
{
    if (b->kvik_jit)
        kj_free(rt, b->kvik_jit);
    b->kvik_jit = NULL;
    for (kjloop *l = b->kvik_jit_loops, *next; l; l = next) {
        next = l->next;
        if (l->k)
            kj_free(rt, l->k);
        free(l);
    }
    b->kvik_jit_loops = NULL;
}

/* What compiled code k holds, for the GC. */
static void kj_mark(JSRuntime *rt, kjfunc *k, JS_MarkFunc *mark_func)
{
    for (int i = 0; i < k->nrefs; i++)
        JS_MarkValue(rt, k->refs[i], mark_func);
    for (int i = 0; i < k->nobjs; i++)
        mark_func(rt, &k->shapes[i]->header);
    for (int s = 0; s < KJ_MAX_ARRAYS; s++)
        if (k->recs[s])
            mark_func(rt, &k->recs[s]->header);
}

/* The GC sees the code that compiled code holds: through its realm, that code can lead back to the compiled function. */
static void kvik_jit_mark(JSRuntime *rt, JSFunctionBytecode *b, JS_MarkFunc *mark_func)
{
    if (b->kvik_jit)
        kj_mark(rt, b->kvik_jit, mark_func);
    for (kjloop *l = b->kvik_jit_loops; l; l = l->next)
        if (l->k)
            kj_mark(rt, l->k, mark_func);
}

/* Count the calls of b again before its next try, or keep it in the interpreter after the last. */
static void kj_retry(JSFunctionBytecode *b)
{
    uint32_t tries = (b->kvik_jit_calls >> 24) + 1;
    b->kvik_jit_state = tries < KJ_TRIES ? 0 : KS_NEVER;
    b->kvik_jit_calls = tries << 24;
}

/* A frame of an exit, with its values made from the registers before the interpreter runs. */
typedef struct {
    JSFunctionBytecode *b;
    int pc, nargs, nvars, sp;
    JSValue *v;
    uint8_t *keep; /* the variables that the code of a loop left alone (V_KEEP): the frame keeps their values; or NULL */
    uint8_t *make; /* 1 + the closure (V_CLOS) that each variable and stack value holds, made in the frame; or NULL */
    JSValue clos[KJ_MAX_CLOS]; /* the bytecode of each closure that the frame makes, held, or undefined */
    JSAtom clos_names[KJ_MAX_CLOS]; /* its name, an atom of the bytecode of the frame, or JS_ATOM_NULL */
} kjframe;

/* The frames of the exit that the interpreter rebuilds now: each one after the first in the call of the one before. */
static _Thread_local struct {
    kjframe *f;
    int n, next;
} kj_resume;

/* The value that v names when the code of k left; made[i] is literal i, once an exit made it. */
static JSValue kj_give(kjfunc *k, sv v, JSValue *made)
{
    double *regs = k->env.regs;
    switch (v.k) {
    case V_LIT: {
        /* one object for each literal, as each value that names it is the same object */
        if (JS_IsUndefined(made[v.r])) {
            const klit *l = &k->lits[v.r];
            JSValue o = l->arr ? JS_NewArray(k->ctx) : JS_NewObject(k->ctx);
            if (JS_IsException(o))
                abort();
            for (int i = 0; i < l->n; i++) {
                JSValue x = kj_give(k, l->vals[i], made);
                int r = l->arr ? JS_DefinePropertyValueUint32(k->ctx, o, (uint32_t)i, x, JS_PROP_C_W_E)
                               : JS_DefinePropertyValue(k->ctx, o, l->atoms[i], x, JS_PROP_C_W_E);
                if (r < 0)
                    abort();
            }
            made[v.r] = o;
        }
        return js_dup(made[v.r]);
    }
    case V_NUM: return v.orundef && regs[v.ur] != 0 ? JS_UNDEFINED : kj_box(k->ctx, v.isbool, regs[v.r]);
    case V_CMP: {
        double a = regs[v.ca], b = regs[v.cb];
        int r = v.cond == IRC_LT ? a < b : v.cond == IRC_LE ? a <= b : v.cond == IRC_GT ? a > b
              : v.cond == IRC_GE ? a >= b : v.cond == IRC_EQ ? a == b : a != b;
        return JS_NewBool(k->ctx, r ^ v.neg);
    }
    case V_ITER: {
        /* the iterator of the array at the next index, as an exit of JavaScriptCore makes it; a done one is undefined */
        if (v.cb < 2 && v.ca == KJ_DONE)
            return JS_UNDEFINED;
        JSValue a = v.cb == 1 || v.cb == 2 ? js_dup(JS_MKPTR(JS_TAG_OBJECT, k->env.arrays[v.r].obj)) : kj_give(k, (sv){.k = V_LIT, .r = v.r}, made);
        JSValue it = js_create_array_iterator(k->ctx, a, 0, NULL, v.pairs ? JS_ITERATOR_KIND_KEY_AND_VALUE : JS_ITERATOR_KIND_VALUE);
        JS_FreeValue(k->ctx, a);
        if (JS_IsException(it))
            abort();
        ((JSArrayIteratorData *)JS_GetOpaque(it, JS_CLASS_ARRAY_ITERATOR))->idx =
            v.cb >= 2 ? (uint32_t)k->env.regs[v.ca] : v.ca;
        return it;
    }
    case V_NEXT: return js_dup(JS_MKPTR(JS_TAG_OBJECT, kj_own_object(JS_VALUE_GET_OBJ(k->ctx->class_proto[JS_CLASS_ARRAY_ITERATOR]), JS_ATOM_next)));
    case V_CATCH: return JS_NewCatchOffset(k->ctx, 0);
    case V_UNDEF: return JS_UNDEFINED;
    case V_NULL: return JS_NULL;
    case V_NONE: return v.none == NONE_UNINIT ? JS_UNINITIALIZED : JS_UNDEFINED;
    case V_ARR: case V_REC: return js_dup(JS_MKPTR(JS_TAG_OBJECT, k->env.arrays[v.r].obj));
    case V_STR: return js_dup(JS_MKPTR(JS_TAG_STRING, k->strs[v.r]));
    case V_OBJ: return js_dup(JS_MKPTR(JS_TAG_OBJECT, k->objs[v.r]));
    case V_FUNC: return js_dup(*k->cells[v.r]);
    default: return js_dup(JS_MKPTR(JS_TAG_OBJECT, v.obj)); /* V_MATH, V_MATHFN, V_CHARAT */
    }
}

/* The values of frames from..n of fr, when the call that should have taken them failed before its frame did (a stack
   overflow, an interrupt). */
static void kj_unclaimed(JSContext *ctx, kjframe *fr, int from, int n)
{
    if (kj_resume.f != fr || kj_resume.next != from)
        return;
    for (int l = from; l < n; l++)
        for (int i = 0; i < fr[l].nvars + fr[l].sp; i++)
            JS_FreeValue(ctx, fr[l].v[i]);
    kj_resume.f = NULL;
}

/* Called by JS_CallInternal in the frame of a call with JS_CALL_FLAG_KVIK_RESUME, before its first op: the frame sf of
   b goes on as the next frame of the exit gives it, with its variables and stack, from its pc. A frame that called the
   function of the next one makes that call, which rebuilds the next frame, and takes its result as the call op would.
   Returns 1 with *ret when the call returned, 2 when it threw, or 0: the interpreter runs the frame from *pc with the
   stack up to *sp. */
static int kvik_jit_resume(JSFunctionBytecode *b, JSStackFrame *sf, JSValue **sp, uint8_t **pc, JSValue *ret)
{
    if (!kj_resume.f || kj_resume.f[kj_resume.next].b != b)
        abort();
    kjframe *all = kj_resume.f, *fr = &all[kj_resume.next++];
    int n = kj_resume.n, inner = kj_resume.next;
    JSContext *ctx = b->realm;
    for (int i = 0; i < fr->nargs; i++) {
        if (fr->keep && fr->keep[i])
            continue;
        if (i < sf->arg_count)
            set_value(ctx, &sf->arg_buf[i], fr->v[i]);
        else
            JS_FreeValue(ctx, fr->v[i]);
    }
    for (int i = 0; i < b->var_count; i++)
        if (!fr->keep || !fr->keep[fr->nargs + i])
            set_value(ctx, &sf->var_buf[i], fr->v[fr->nargs + i]);
    JSValue *stack = sf->var_buf + b->var_count;
    for (int i = 0; i < fr->sp; i++)
        stack[i] = fr->v[fr->nvars + i];
    /* the closures that the code made, made again as OP_fclosure makes them, now that the variables that they refer to
       are set: one object for each, which each value that held it takes */
    if (fr->make) {
        JSValue made[KJ_MAX_CLOS];
        for (int r = 0; r < KJ_MAX_CLOS; r++)
            made[r] = JS_UNDEFINED;
        JSVarRef **var_refs = JS_VALUE_GET_OBJ(sf->cur_func)->u.func.var_refs;
        for (int i = 0; i < fr->nvars + fr->sp; i++) {
            if (!fr->make[i])
                continue;
            int r = fr->make[i] - 1;
            if (JS_IsUndefined(made[r])) {
                made[r] = js_closure(ctx, js_dup(fr->clos[r]), var_refs, sf);
                if (JS_IsException(made[r]) || (fr->clos_names[r] != JS_ATOM_NULL &&
                                                JS_DefineObjectName(ctx, made[r], fr->clos_names[r], JS_PROP_CONFIGURABLE) < 0))
                    abort();
            }
            JSValue c = js_dup(made[r]);
            if (i >= fr->nvars)
                stack[i - fr->nvars] = c;
            else if (i >= fr->nargs)
                set_value(ctx, &sf->var_buf[i - fr->nargs], c);
            else if (i < sf->arg_count)
                set_value(ctx, &sf->arg_buf[i], c);
            else
                JS_FreeValue(ctx, c);
        }
        for (int r = 0; r < KJ_MAX_CLOS; r++)
            JS_FreeValue(ctx, made[r]);
    }
    *sp = stack + fr->sp;
    *pc = b->byte_code_buf + fr->pc;
    if (inner == n) {
        kj_resume.f = NULL;
        return 0;
    }
    /* the op at pc calls the function of the next frame; a method call has its receiver below the function */
    uint8_t *at = *pc;
    int op = *at;
    int method = op == OP_call_method || op == OP_tail_call_method;
    int argc = op >= OP_call0 && op <= OP_call3 ? op - OP_call0 : get_u16(at + 1);
    JSValue *argv = *sp - argc;
    *pc = at + short_opcode_info(op).size;
    sf->cur_pc = *pc;
    JSValue r = JS_CallInternal(ctx, argv[-1], method ? argv[-2] : JS_UNDEFINED, JS_UNDEFINED, argc, vc(argv),
                                JS_CALL_FLAG_KVIK_RESUME);
    kj_unclaimed(ctx, all, inner, n);
    if (JS_IsException(r))
        return 2;
    if (op == OP_tail_call || op == OP_tail_call_method) {
        *ret = r;
        return 1;
    }
    for (int i = -1 - method; i < argc; i++)
        JS_FreeValue(ctx, argv[i]);
    *sp = argv - 1 - method;
    *(*sp)++ = r;
    return 0;
}

/* The frames of exit e of k, with their values: made before any JS runs, and before k may be dropped. */
static kjframe *kj_frames(kjfunc *k, const kexit *e)
{
    kjframe *fr = ir_must(calloc(e->nlev, sizeof(kjframe)));
    JSValue made[KJ_MAX_LITS];
    for (int i = 0; i < KJ_MAX_LITS; i++)
        made[i] = JS_UNDEFINED;
    for (int l = 0; l < e->nlev; l++) {
        const klevel *lv = &e->lev[l];
        fr[l] = (kjframe){lv->b, lv->pc, lv->nargs, lv->nvars, lv->sp,
                          ir_must(malloc((lv->nvars + lv->sp) * sizeof(JSValue) + 1)), NULL, NULL, {0}, {0}};
        for (int r = 0; r < KJ_MAX_CLOS; r++)
            fr[l].clos[r] = JS_UNDEFINED;
        for (int i = 0; i < lv->nvars + lv->sp; i++) {
            /* a closure: made in the frame when its variables are set (kvik_jit_resume) */
            if (lv->v[i].k == V_CLOS) {
                int r = lv->v[i].r;
                if (!fr[l].make)
                    fr[l].make = ir_must(calloc(lv->nvars + lv->sp + 1, 1));
                fr[l].make[i] = (uint8_t)(r + 1);
                if (JS_IsUndefined(fr[l].clos[r]))
                    fr[l].clos[r] = js_dup(JS_MKPTR(JS_TAG_FUNCTION_BYTECODE, k->clos[r]));
                fr[l].clos_names[r] = k->clos_names[r];
                fr[l].v[i] = JS_UNDEFINED;
                continue;
            }
            /* a variable that the code left alone, or wrote through its cell: the frame holds its value */
            if (lv->v[i].k == V_KEEP) {
                if (!fr[l].keep)
                    fr[l].keep = ir_must(calloc(lv->nvars + 1, 1));
                fr[l].keep[i] = 1;
                fr[l].v[i] = JS_UNDEFINED;
                continue;
            }
            fr[l].v[i] = kj_give(k, lv->v[i], made);
        }
    }
    for (int i = 0; i < KJ_MAX_LITS; i++)
        JS_FreeValue(k->ctx, made[i]);
    return fr;
}

/* Free the n frames of an exit. */
static void kj_free_frames(JSRuntime *rt, kjframe *fr, int n)
{
    for (int l = 0; l < n; l++) {
        free(fr[l].v);
        free(fr[l].keep);
        free(fr[l].make);
        for (int r = 0; r < KJ_MAX_CLOS; r++)
            JS_FreeValueRT(rt, fr[l].clos[r]);
    }
    free(fr);
}

/* The value that a run of k gives when it returned (IR_OK) or an interrupt stopped it (IR_STOP: its error is
   pending). */
static JSValue kj_returned(kjfunc *k, int status)
{
    kj_put_arrays(k);
    k->hits++;
    k->streak = 0;
    k->frame = NULL;
    return status == IR_STOP    ? JS_EXCEPTION
           : k->ret == KR_UNDEF ? JS_UNDEFINED
                                : kj_box(k->ctx, k->ret == KR_BOOL, k->env.ret);
}

/* After a run of k, the code of the function fo or of its loop at head, that failed a guard (status -1) or left
   (IR_BAIL), with the interrupt counter at `counter` when its code began: the frames of its exit, n in *nlev, or NULL
   for none. An exit kept the work of the code, a hit, when the code polled at loop heads KJ_LOOP_RUN times or more
   (once at each arrival at a loop head and at each jump back; a poll that ran out set the counter back up, which makes
   the count negative); else the entry and the exit cost more than the interpreter would, a miss. Compiled code that keeps missing is freed, and *drop says what comes next (KD_). */
static kjframe *kj_left(kjfunc *k, JSObject *fo, int head, int status, int counter, int *nlev, int *drop)
{
    JSContext *ctx = k->ctx;
    kexit *e = status == IR_BAIL ? &k->exits[k->env.exit] : NULL;
    *nlev = e ? e->nlev : 0;
    *drop = KD_KEEP;
    kjframe *fr = *nlev ? kj_frames(k, e) : NULL;
    k->frame = NULL;
    /* exit 0 runs the call again: the variables keep their arrays */
    if (fr)
        kj_put_arrays(k);
    if (e && (kj_log || kj_report) && !e->taken)
        kj_say(ctx, fo, head, "left", "at exit %d, with %d frames%s%s", k->env.exit, *nlev, e->why ? ": " : "",
               e->why ? e->why : "");
    if (e)
        e->taken = 1;
    int runs = counter - ctx->interrupt_counter;
    if (fr && (runs < 0 || runs >= KJ_LOOP_RUN)) {
        k->hits++;
        k->streak = 0;
        return fr;
    }
    k->bails += status == IR_BAIL;
    /* code that a guard keeps out, which the drop takes a while to see */
    if (status < 0 && !k->hits && !k->bails && k->misses == KJ_MISSED - 1 && (kj_log || kj_report))
        kj_say(ctx, fo, head, "missed", "a guard failed at each of its first %d %s", KJ_MISSED,
               head < 0 ? "calls" : "entries");
    k->streak++;
    if (++k->misses > KJ_DROP_MISSES && (k->misses > k->hits || k->streak > KJ_DROP_MISSES)) {
        *drop = k->hits > k->misses ? KD_AGAIN : k->bails * 2 > k->misses ? KD_NEVER : KD_RETRY;
        kj_dropped += kj_report != 0;
        if (kj_log || kj_report)
            kj_say(ctx, fo, head, "dropped", "it missed %llu times (%llu left for the interpreter), held %llu times",
                   (unsigned long long)k->misses, (unsigned long long)k->bails, (unsigned long long)k->hits);
        kj_free(ctx->rt, k);
        kj_free_unused();
    }
    return fr;
}

/* kj_compile, counted in the report. */
static kjfunc *kj_compile_counted(JSContext *ctx, JSObject *p, int argc, JSValueConst *argv, JSStackFrame *sf,
                                  int head, char *err, size_t errn, int *kinds)
{
    struct timespec t0, t1;
    if (kj_report)
        clock_gettime(CLOCK_MONOTONIC, &t0);
    kjfunc *k = kj_compile(ctx, p, argc, argv, sf, head, err, errn, kinds);
    if (kj_report) {
        clock_gettime(CLOCK_MONOTONIC, &t1);
        pthread_mutex_lock(&kj_report_lock);
        kj_tries++;
        kj_compiled += k != NULL;
        kj_compile_ns += (uint64_t)(t1.tv_sec - t0.tv_sec) * 1000000000u + (uint64_t)(t1.tv_nsec - t0.tv_nsec);
        if (k)
            kj_report_code((ptrdiff_t)k->code_size);
        pthread_mutex_unlock(&kj_report_lock);
    }
    return k;
}

/* Called by JS_CallInternal for each call of a bytecode function that is not a constructor call, before it makes a
   frame: runs the compiled code. Returns 1 with *ret when the code returned, threw, or left: an exit makes the call
   again with JS_CALL_FLAG_KVIK_RESUME, whose frame goes on from where the code left. */
static int kvik_jit_call(JSContext *caller_ctx, JSObject *p, JSFunctionBytecode *b, JSValueConst this_obj,
                         JSValueConst new_target, int argc, JSValueConst *argv, int flags, JSValue *ret)
{
    /* The function looks up Math in its own realm. */
    JSContext *ctx = b->realm;
    if (b->kvik_jit_state != KS_READY) {
        pthread_once(&kj_once, kj_settings);
        if (!kj_enabled || b->func_kind != JS_FUNC_NORMAL || atomic_load(&kj_no_memory) ||
            atomic_load(&kj_code_bytes) >= KJ_CODE_BUDGET) {
            b->kvik_jit_state = KS_NEVER;
            if (kj_log || kj_report)
                kj_say(ctx, p, -1, "not compiled", "%s",
                       !kj_enabled                           ? "the JIT is off"
                       : b->func_kind != JS_FUNC_NORMAL      ? kj_never(b)
                       : atomic_load(&kj_no_memory)          ? "the system gives no executable memory"
                                                             : "the compiled code of the program is at its limit");
            return 0;
        }
        b->kvik_jit_calls++;
        if ((b->kvik_jit_calls & 0xffffff) < kj_waits[b->kvik_jit_calls >> 24])
            return 0;
        char err[200];
        int kinds;
        kjfunc *k = kj_compile_counted(ctx, p, argc, argv, NULL, -1, err, sizeof err, &kinds);
        if (!k) {
            if (kinds)
                kj_retry(b);
            else
                b->kvik_jit_state = KS_NEVER;
            if (kj_log || kj_report)
                kj_say(ctx, p, -1, "not compiled", "%s", err);
            return 0;
        }
        b->kvik_jit = k;
        b->kvik_jit_state = KS_READY;
    }
    kjfunc *k = b->kvik_jit;
    int counter = ctx->interrupt_counter;
    int status = kj_enter(k, p, argc, argv);
    if (status == IR_OK || status == IR_STOP) {
        *ret = kj_returned(k, status);
        return 1;
    }
    int nlev, drop;
    kjframe *fr = kj_left(k, p, -1, status, counter, &nlev, &drop);
    if (drop != KD_KEEP)
        b->kvik_jit = NULL;
    if (drop == KD_NEVER) {
        b->kvik_jit_state = KS_NEVER;
    } else if (drop == KD_RETRY) {
        kj_retry(b);
    } else if (drop == KD_AGAIN) {
        b->kvik_jit_state = 0;
        b->kvik_jit_calls &= 0xff000000u;
    }
    if (!fr)
        return 0;
    kj_resume.f = fr;
    kj_resume.n = nlev;
    kj_resume.next = 0;
    *ret = JS_CallInternal(caller_ctx, JS_MKPTR(JS_TAG_OBJECT, p), this_obj, new_target, argc, argv,
                           flags | JS_CALL_FLAG_KVIK_RESUME);
    kj_unclaimed(ctx, fr, 0, nlev);
    kj_free_frames(ctx->rt, fr, nlev);
    return 1;
}

/* The state of the sequence that spreads the calls of kvik_jit_loop (xorshift32). */
static _Thread_local uint32_t kj_loop_spread = 2463534242u;

/* Whether a loop of b has compiled code. */
static int kj_has_loops(JSFunctionBytecode *b)
{
    for (kjloop *l = b->kvik_jit_loops; l; l = l->next)
        if (l->k)
            return 1;
    return 0;
}

/* Run the code of loop l in frame sf of b, from its head: as kvik_jit_loop returns. */
static int kj_run_loop(kjloop *l, JSFunctionBytecode *b, JSStackFrame *sf, JSValue **sp, uint8_t **pc, JSValue *ret)
{
    JSContext *ctx = b->realm;
    kjfunc *k = l->k;
    int counter = ctx->interrupt_counter;
    k->frame = sf;
    int status = kj_enter(k, JS_VALUE_GET_OBJ(sf->cur_func), 0, NULL);
    if (status == IR_OK || status == IR_STOP) {
        *ret = kj_returned(k, status);
        return status == IR_STOP ? 2 : 1;
    }
    int nlev, drop;
    /* the code of a loop starts at the poll of its head */
    kjframe *fr = kj_left(k, JS_VALUE_GET_OBJ(sf->cur_func), l->head, status, counter - 1, &nlev, &drop);
    if (drop != KD_KEEP) {
        l->k = NULL;
        l->backs = 0;
        l->never = drop == KD_NEVER || (drop == KD_RETRY && ++l->tries == KJ_TRIES);
    }
    if (!fr)
        return 0;
    /* the first frame of the exit is sf, which goes on at once; the next ones are calls that it makes */
    kj_resume.f = fr;
    kj_resume.n = nlev;
    kj_resume.next = 0;
    int r = kvik_jit_resume(b, sf, sp, pc, ret);
    kj_free_frames(ctx->rt, fr, nlev);
    return r;
}

/* Called by the interpreter at a jump back to a loop head, at *pc of frame sf of b with the stack up to *sp, when
   b->kvik_jit_backs reaches 0: counts the jumps back to the head, compiles the loop when it is hot, and runs its code.
   Returns as kvik_jit_resume does: 1 with *ret when the function returned (a normal one: the return of a generator or
   an async function is return_async, outside the subset), 2 when it threw, or 0: the interpreter goes on from *pc with
   the stack up to *sp. */
static int kvik_jit_loop(JSFunctionBytecode *b, JSStackFrame *sf, JSValue **sp, uint8_t **pc, JSValue *ret)
{
    JSContext *ctx = b->realm;
    pthread_once(&kj_once, kj_settings);
    if (!kj_enabled || atomic_load(&kj_no_memory)) {
        b->kvik_jit_backs = INT32_MIN;
        return 0;
    }
    int head = (int)(*pc - b->byte_code_buf);
    kjloop *l = b->kvik_jit_loops;
    while (l && l->head != head)
        l = l->next;
    if (!l) {
        l = ir_must(calloc(1, sizeof *l));
        l->head = head;
        l->next = b->kvik_jit_loops;
        b->kvik_jit_loops = l;
    } else {
        l->backs += kj_has_loops(b) ? 1 : KJ_LOOP_SAMPLE;
    }
    /* the code of a loop starts with no stack: a loop in a try block or a for-of loop has some */
    int empty = *sp == sf->var_buf + b->var_count;
    if (!l->k && !l->never && empty && l->backs >= kj_loop_waits[l->tries] &&
        atomic_load(&kj_code_bytes) < KJ_CODE_BUDGET) {
        char err[200];
        int kinds;
        l->k = kj_compile_counted(ctx, JS_VALUE_GET_OBJ(sf->cur_func), 0, NULL, sf, head, err, sizeof err, &kinds);
        if (!l->k) {
            l->backs = 0;
            l->never = !kinds || ++l->tries == KJ_TRIES;
            if (kj_log || kj_report)
                kj_say(ctx, JS_VALUE_GET_OBJ(sf->cur_func), head, "not compiled", "%s", err);
        }
    }
    kjloop *run = l->k && empty ? l : NULL;
    kj_loop_spread ^= kj_loop_spread << 13;
    kj_loop_spread ^= kj_loop_spread >> 17;
    kj_loop_spread ^= kj_loop_spread << 5;
    b->kvik_jit_backs = kj_has_loops(b) ? -1 : -(int32_t)(KJ_LOOP_SAMPLE - 4 + kj_loop_spread % 9);
    return run ? kj_run_loop(run, b, sf, sp, pc, ret) : 0;
}
