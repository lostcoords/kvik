/* The report of the JIT (kvik --jit-report): where the work of the program ran, and why the functions that ran
   most in the interpreter did not compile. compile.c includes this file.

   Each interrupt poll is a sample of the running function: in the interpreter about every 10000 calls and backward
   jumps, in compiled code about every 10000 loop iterations. A sample counts work, not time: the time inside a C function is not in
   it. The poll at the entry of a call runs in the frame of the caller, so a function called from native code, such as
   a callback of Array.prototype.map, gives its entry samples to the native bucket. Each decision of the JIT about the
   code of a function (kj_say) becomes its verdict, and each one about a loop of it the verdict of that loop. A row is a function by its name and place in the source, so the copies of one
   function in several runtimes add up. At exit the rows with the most samples in the interpreter go to stderr. */

/* The last decision about the code of a loop that starts at a line. */
typedef struct {
    int line;
    char *verdict;
} kjloopverdict;

typedef struct {
    char *where;
    uint64_t compiled, interpreted;
    char *verdict; /* the last decision about the code of the function, or NULL */
    kjloopverdict *loops; /* by line */
    size_t nloops;
} kjrow;

static int kj_report;
static pthread_mutex_t kj_report_lock = PTHREAD_MUTEX_INITIALIZER;
static kjrow *kj_rows;
static size_t kj_nrows, kj_rows_cap;
/* The samples outside a bytecode frame: in native code, or at the entry of a call from it. */
static uint64_t kj_elsewhere;
/* What the JIT did, for the summary: compiles tried and done, code dropped, the time of the compiles, and the bytes of
   machine code now and at most (the runtime frees its code before the report, at exit). */
static uint64_t kj_tries, kj_compiled, kj_dropped, kj_compile_ns;
static size_t kj_code_now, kj_code_peak;

/* The bytes of machine code changed by delta. Under kj_report_lock. */
static void kj_report_code(ptrdiff_t delta)
{
    kj_code_now += delta;
    if (kj_code_now > kj_code_peak)
        kj_code_peak = kj_code_now;
}

/* The function whose compiled code runs, on this thread. */
static _Thread_local JSObject *kj_running;
/* The state of the sequence that spreads the samples (xorshift32, with the same start at each run). */
static _Thread_local uint32_t kj_spread = 2463534242u;

/* The name of the function of bytecode b, whose object is fo or NULL: `<top level>` for the top level of a module, its
   name in the source, else the own name property that a method or a function in a field gets where it is defined
   (Function.prototype.name), else `<anonymous>`. Runs no JS and allocates nothing: it runs in the interrupt poll too. */
static void kj_name(JSContext *ctx, JSFunctionBytecode *b, JSObject *fo, char *out, size_t size)
{
    if (b->func_name == JS_ATOM__eval_) {
        snprintf(out, size, "<top level>");
        return;
    }
    if (b->func_name != JS_ATOM_NULL) {
        JS_AtomGetStr(ctx, out, (int)size, b->func_name);
        return;
    }
    JSProperty *pr;
    JSShapeProperty *prs = fo ? find_own_property(&pr, fo, JS_ATOM_name) : NULL;
    JSString *p = prs && (prs->flags & JS_PROP_TMASK) == JS_PROP_NORMAL &&
                          JS_VALUE_GET_TAG(pr->u.value) == JS_TAG_STRING
                      ? JS_VALUE_GET_STRING(pr->u.value)
                      : NULL;
    size_t n = 0;
    for (uint32_t i = 0; p && i < p->len && n + UTF8_CHAR_LEN_MAX < size; i++)
        n += utf8_encode((uint8_t *)out + n, p->is_wide_char ? str16(p)[i] : str8(p)[i]);
    out[n] = 0;
    if (!n)
        snprintf(out, size, "<anonymous>");
}

/* `<name> (<file>:<line>:<column>)` of the function fo. */
static void kj_where(JSContext *ctx, JSObject *fo, char *out, size_t size)
{
    JSFunctionBytecode *b = fo->u.func.function_bytecode;
    char name[64], file[192] = "?";
    kj_name(ctx, b, fo, name, sizeof name);
    if (b->filename != JS_ATOM_NULL)
        JS_AtomGetStr(ctx, file, sizeof file, b->filename);
    snprintf(out, size, "%s (%s:%d:%d)", name, file, b->line_num, b->col_num);
}

/* Why the code of `b` never compiles as a whole, whatever its calls, or NULL: only its loops do. */
static const char *kj_never(JSFunctionBytecode *b)
{
    if (b->func_name == JS_ATOM__eval_)
        return "the top level of a module runs once, and only its loops compile";
    if (b->func_kind != JS_FUNC_NORMAL)
        return "a generator or an async function, whose loops alone compile";
    return NULL;
}

/* The row of `where`, made when it is new. NULL when memory runs out. Under kj_report_lock. */
static kjrow *kj_row(const char *where)
{
    for (size_t i = 0; i < kj_nrows; i++)
        if (!strcmp(kj_rows[i].where, where))
            return &kj_rows[i];
    if (kj_nrows == kj_rows_cap) {
        size_t cap = kj_rows_cap ? kj_rows_cap * 2 : 256;
        kjrow *rows = realloc(kj_rows, cap * sizeof *rows);
        if (!rows)
            return NULL;
        kj_rows = rows;
        kj_rows_cap = cap;
    }
    char *copy = strdup(where);
    if (!copy)
        return NULL;
    kj_rows[kj_nrows] = (kjrow){.where = copy};
    return &kj_rows[kj_nrows++];
}

/* Make `<what>: <details>` the verdict of the function at `where`, or of its loop at `line` (0: none). */
static void kj_report_verdict(const char *where, int line, const char *what, const char *details)
{
    char verdict[512];
    snprintf(verdict, sizeof verdict, "%s: %s", what, details);
    pthread_mutex_lock(&kj_report_lock);
    kjrow *row = kj_row(where);
    char **slot = row ? &row->verdict : NULL;
    if (row && line) {
        size_t i = 0;
        while (i < row->nloops && row->loops[i].line < line)
            i++;
        if (i == row->nloops || row->loops[i].line != line) {
            kjloopverdict *loops = realloc(row->loops, (row->nloops + 1) * sizeof *loops);
            if (loops) {
                memmove(loops + i + 1, loops + i, (row->nloops - i) * sizeof *loops);
                loops[i] = (kjloopverdict){line, NULL};
                row->loops = loops;
                row->nloops++;
            }
            slot = loops ? &loops[i].verdict : NULL;
        } else {
            slot = &row->loops[i].verdict;
        }
    }
    if (slot) {
        free(*slot);
        *slot = strdup(verdict);
    }
    pthread_mutex_unlock(&kj_report_lock);
}

/* Called by __js_poll_interrupts (patches/0001-jit-hooks.patch) at each poll: a sample of the running function. */
static void kvik_jit_sample(JSContext *ctx)
{
    if (!kj_report)
        return;
    /* The next sample comes after 9500 to 10500 ticks: with a fixed period, a loop whose ticks divide it would give
       each sample to the same point of its iteration. */
    kj_spread ^= kj_spread << 13;
    kj_spread ^= kj_spread >> 17;
    kj_spread ^= kj_spread << 5;
    ctx->interrupt_counter = JS_INTERRUPT_COUNTER_INIT - 500 + (int)(kj_spread % 1001);
    JSObject *fo = kj_running;
    int compiled = fo != NULL;
    if (!fo) {
        JSStackFrame *sf = ctx->rt->current_stack_frame;
        JSObject *o = sf && JS_VALUE_GET_TAG(sf->cur_func) == JS_TAG_OBJECT ? JS_VALUE_GET_OBJ(sf->cur_func) : NULL;
        if (o && js_class_has_bytecode(o->class_id))
            fo = o;
    }
    JSFunctionBytecode *b = fo ? fo->u.func.function_bytecode : NULL;
    char where[320];
    if (fo)
        kj_where(ctx, fo, where, sizeof where);
    pthread_mutex_lock(&kj_report_lock);
    kjrow *row = b ? kj_row(where) : NULL;
    if (!row) {
        kj_elsewhere++;
    } else {
        *(compiled ? &row->compiled : &row->interpreted) += 1;
        if (!row->verdict) {
            /* No decision yet: a generator never reaches the JIT, and a function waits for its second call. */
            const char *why = kj_never(b);
            if (!why)
                why = (b->kvik_jit_calls & 0xffffff) < 2 ? "it ran once, and a function compiles at its second call"
                                                         : "it has not compiled yet";
            char verdict[256];
            snprintf(verdict, sizeof verdict, "not compiled: %s", why);
            row->verdict = strdup(verdict);
        }
    }
    pthread_mutex_unlock(&kj_report_lock);
}

static int kj_by_interpreted(const void *a, const void *b)
{
    uint64_t x = ((const kjrow *)a)->interpreted, y = ((const kjrow *)b)->interpreted;
    return x < y ? 1 : x > y ? -1 : 0;
}

/* Print the report to stderr, at exit. The paths in the current folder are relative to it. */
static void kj_report_print(void)
{
    pthread_mutex_lock(&kj_report_lock);
    uint64_t compiled = 0, interpreted = 0;
    for (size_t i = 0; i < kj_nrows; i++) {
        compiled += kj_rows[i].compiled;
        interpreted += kj_rows[i].interpreted;
    }
    uint64_t total = compiled + interpreted + kj_elsewhere;
    double share = total ? 100.0 / (double)total : 0;
    fprintf(stderr,
            "kvik jit report: %llu samples, about one per 10000 calls and loop iterations: %.0f%% in compiled code, %.0f%% in "
            "the interpreter, %.0f%% in native code or at a call from it\n",
            (unsigned long long)total, compiled * share, interpreted * share, kj_elsewhere * share);
    fprintf(stderr, "kvik jit compiles: %llu tried, %llu compiled, %llu dropped, %.1f ms, at most %.1f KB of code\n",
            (unsigned long long)kj_tries, (unsigned long long)kj_compiled, (unsigned long long)kj_dropped,
            kj_compile_ns / 1e6, kj_code_peak / 1024.0);
    qsort(kj_rows, kj_nrows, sizeof *kj_rows, kj_by_interpreted);
    char cwd[1024];
    size_t cut = getcwd(cwd, sizeof cwd) ? strlen(cwd) : 0;
    for (size_t i = 0; i < kj_nrows && i < 20 && kj_rows[i].interpreted; i++) {
        kjrow *row = &kj_rows[i];
        char *where = row->where, *file = strstr(where, " (");
        fprintf(stderr, "%5.1f%%  ", row->interpreted * share);
        if (cut && file && !strncmp(file + 2, cwd, cut) && file[2 + cut] == '/')
            fprintf(stderr, "%.*s (%s", (int)(file - where), where, file + 3 + cut);
        else
            fputs(where, stderr);
        fprintf(stderr, ": %s", row->verdict ? row->verdict : "");
        for (size_t l = 0; l < row->nloops; l++)
            fprintf(stderr, "; the loop at line %d: %s", row->loops[l].line, row->loops[l].verdict);
        fputc('\n', stderr);
    }
    pthread_mutex_unlock(&kj_report_lock);
}
