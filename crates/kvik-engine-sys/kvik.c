/* A unity build of QuickJS-NG with the patches of patches/, the kernel tier of kernel/, and the helpers of kvik that
   read its module records. quickjs.h has no API for the status of a module; an upstream JS_GetModuleStatus would
   replace those helpers. */

#include "quickjs/quickjs.c"
#include "kernel/kernel.c"

/* The result of kvik_module_sync_check. */
enum { KVIK_SYNC_OK, KVIK_SYNC_CYCLE, KVIK_SYNC_ASYNC };

static int kvik_check(JSModuleDef *m, JSModuleDef ***seen, int *count, int *size)
{
    int i, result;

    if (m->status == JS_MODULE_STATUS_EVALUATING || m->status == JS_MODULE_STATUS_LINKING)
        return KVIK_SYNC_CYCLE;
    if (m->status == JS_MODULE_STATUS_EVALUATING_ASYNC || m->has_tla)
        return KVIK_SYNC_ASYNC;
    for (i = 0; i < *count; i++) {
        if ((*seen)[i] == m)
            return KVIK_SYNC_OK;
    }
    if (*count == *size) {
        *size = *size * 2 + 8;
        *seen = realloc(*seen, sizeof(**seen) * *size);
    }
    (*seen)[(*count)++] = m;
    for (i = 0; i < m->req_module_entries_count; i++) {
        result = kvik_check(m->req_module_entries[i].module, seen, count, size);
        if (result != KVIK_SYNC_OK)
            return result;
    }
    return KVIK_SYNC_OK;
}

/* Whether the graph of the compiled module m can link and evaluate in one call: KVIK_SYNC_CYCLE when it reaches a
   module that links or evaluates now, and KVIK_SYNC_ASYNC when a module of it has a top-level await, also one that
   ran, as Node refuses it. The root m itself is not checked. */
int kvik_module_sync_check(JSModuleDef *m)
{
    JSModuleDef **seen = NULL;
    int i, count = 0, size = 0, result = KVIK_SYNC_OK;

    for (i = 0; i < m->req_module_entries_count && result == KVIK_SYNC_OK; i++)
        result = kvik_check(m->req_module_entries[i].module, &seen, &count, &size);
    free(seen);
    return result;
}
