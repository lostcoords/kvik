# Codebase Reduction Plan (`KVIK-50`)

Goal: cut as much code as possible across the non-TUI codebase (~15,000–17,500 LOC, ~32–36%+) **without breaking any user-facing feature, without losing performance, and without losing Node compatibility**.

> **Scope note:** `kvik-tui` (8,662 LOC), `kvik-term` (4,237 LOC), vendored QuickJS-NG C (`kvik-engine-sys/quickjs/`), and auto-generated `kvik-engine-sys/src/bindings.rs` (2,162 LOC) are intentionally excluded.

## Baseline (2026-12-08)

These line counts and future savings are estimates from the original audit. Recheck the current code and coverage before starting each chunk.

| Metric | Value |
| --- | --- |
| Total `crates/` code LOC (excl. `quickjs`, `bindgen-libc`) | 62,570 |
| Non-TUI code LOC (14 crates) | 49,671 |
| Non-TUI handwritten code LOC (excl. `bindings.rs`) | **47,509** |
| Non-TUI golden JSON snapshots (`expected.json`) | **2,186** |
| **Targetable baseline** | **49,695** |
| Node conformance baseline (`compat/baseline.txt`) | 102/117 builtins, 41/58 packages |

### Per-Crate Baseline (Non-TUI)

| Crate | Code LOC | Notable Subdirectories |
| --- | ---: | --- |
| `kvik-node` | 13,785 | `modules/` 10,309, `types/` 1,602, `tests/` 1,459 (+1,584 JSON), `src/` 371 |
| `kvik-core` | 5,850 | `src/` 4,696, `tests/` 568, `modules/` 339, `types/` 229 |
| `kvik-engine` | 5,601 | `src/` 3,451, `tests/` 2,150 |
| `kvik-process` | 4,542 | `src/` 2,084, `modules/` 1,602, `types/` 456, `tests/` 386 |
| `kvik-fs` | 4,007 | `modules/` 2,173, `src/` 629, `types/` 600, `tests/` 593 |
| `kvik-web` | 3,696 | `modules/` 2,659, `types/` 399, `tests/` 319 (+602 JSON), `src/` 277 |
| `kvik-engine-sys` | 2,354 | `bindings.rs` 2,162 (generated), handwritten 192 |
| `kvik-cli` | 2,268 | `tests/` 1,808, `src/` 460 |
| `kvik-http` | 1,758 | `src/lib.rs` 746, `src/tests.rs` 813, `src/testing.rs` 199 |
| `kvik-test` | 1,707 | `modules/` 1,552, `types/` 113, `src/` 32 |
| `kvik-fetch` | 1,434 | `modules/` 863, `src/` 332, `types/` 180, `tests/` 41 |
| `kvik-build` | 1,311 | `src/` 1,311 |
| `kvik-net` | 1,261 | `modules/` 561, `src/` 436, `types/` 191, `tests/` 63 |
| `kvik` | 97 | `src/` 57, `tests/` 40 |

## Non-Negotiable Invariants

1. **Keep all user-facing features & APIs:** `kvik run`, `kvik test`, `kvik compile`, the `kvik` Rust embedding crate, all `node:*` modules, bare builtin specifiers (`import fs from "fs"` as well as `"node:fs"`), all Web globals, and `fetch`.
2. **Keep 100% Node compatibility:** Never regress `compat/baseline.txt` (102/117 builtins, 41/58 packages).
3. **Keep performance:** Verify hot paths with `mise run bench-engine` and `mise run bench-runtimes` (especially `fetch` for `KVIK-20`, `fs`, and startup).
4. **Gates after every chunk:**
   - `mise run fmt`
   - `mise run check`
   - `mise run test`
   - `mise run compat -- --expect`
5. **Dependencies:** Do not add new direct dependencies without user approval (`dependencies.txt` is checked by `mise run check`).

---

## Phase 1 — Delete Internal Duplicate `.d.ts` Files & Declaration Check (~3,430 LOC)

### Chunk 1.1 — Derive internal types from the implementations
- **Vostro:** `KVIK-51` — complete
- **Implementation:** shared implementation paths in `tsconfig.base.json`, including explicit bare builtin aliases (but not bare `test`, which Node reserves for packages). Native declarations remain checked against Rust exports. TUI declarations remain out of scope.
- **Estimated savings:** ~3,430 LOC
- **Why duplicates exist:** `tsconfig.base.json` sets `"types": []` and `"lib": ["es2025"]`, and `kvik-build::check_declarations()` enforced hand-written `declare module "node:*"` files in `types/*.d.ts`. None of these `.d.ts` files are shipped in the binary; they only exist for internal `tsc -p crates/*/tsconfig.json` checks.
- **Changes:**
  1. Keep the ES-only libraries. Browser DOM types add unsupported browser APIs and conflict with kvik; instead, derive global aliases with `typeof import(...)` from kvik’s own implementations.
  2. Map `"node:*"` and bare builtin names (`"fs"`, `"path"`, `"net"`, `"events"`, `"stream"`, `"buffer"`, `"util"`, `"os"`, `"url"`, `"assert"`, `"process"`, `"child_process"`, `"tty"`, `"readline"`, `"timers"`, `"string_decoder"`, `"async_hooks"`, `"module"`, `"test"`, plus subpath variants) in `tsconfig.base.json` `paths` directly to `crates/kvik-*/modules/node/*.ts`.
  3. Delete duplicate module declarations and their equality-only `type-tests/`; retain native declarations and small implementation-derived global aliases:
     - `crates/kvik-node/types/`: keep `native.d.ts` and the `Buffer` global aliases; delete the public module declarations.
     - `crates/kvik-fs/types/fs.d.ts` and `type-tests/modules.ts`.
     - `crates/kvik-process/types/{node-process,child_process,tty}.d.ts` and `type-tests/modules.ts`; derive the `process` global from its implementation.
     - `crates/kvik-net/types/{net,bare}.d.ts` and `type-tests/modules.ts`.
     - `crates/kvik-fetch/types/globals.d.ts`: replace duplicated signatures with aliases; remove `type-tests/globals.ts`.
     - `crates/kvik-web/types/globals.d.ts`: replace duplicated signatures with aliases; remove `type-tests/globals.ts`.
     - `crates/kvik-core/types/globals.d.ts`: retain runtime-only globals and host-backed timer contracts; delete `module.d.ts` and `type-tests/`.
     - `crates/kvik-test/types/test.d.ts` and `type-tests/modules.ts`.
     - Keep `kvik-tui` declarations and tests; inline their small shared comparison helpers after removing the core copies.
  4. **Keep** `types/native.d.ts` and `tests/natives.rs` in every crate so Rust↔TS FFI signatures stay verified.
  5. Delete `check_declarations()` and its unit tests from `crates/kvik-build/src/lib.rs` (~100 LOC).
  6. Remove now-unnecessary `import type * as Declared from "node:..."` and `as unknown as typeof Declared.*` casts across `modules/node/*.ts`.
- **Verification:** `mise run check` (runs `tsc -p` on every crate), `mise run test`, `mise run compat -- --expect`.

#### KVIK-51 verification (2026-12-08)

- Shared import paths resolve both `node:fs` and `fs` to the same implementation. `node:test` stays prefix-only.
- No browser DOM library was added; web/fetch global types refer to kvik implementations. Native declaration/export tests remain intact.
- Assertion narrowing and stream subclass/controller typing are covered by `crates/kvik-node/tests/scripts/{assertions,streams}.ts`, checked by `tsc` and executed by the Rust test suite. Negative cases reach assertion guards.
- `mise run fmt` and `mise run check` pass. `mise run test` passes with **367 passing test invocations**; the final run uses `RUST_TEST_THREADS=1` after a concurrent run hung in the existing terminal suspend test.
- Net reduction: **2,627 code/config lines**. Native contracts, assertion narrowing, stream subclass hooks, web-stream controller inference, and non-constructible web classes remain checked.
- Both review passes used Luna; review findings were resolved without changing the engine or adding dependencies.
- `mise run compat -- --expect` exits 0: **102/117 builtins, 41/58 packages**, unchanged from the baseline.
- Real CLI smoke: `kvik run`, `kvik test`, `kvik compile`, and the compiled executable each exit 0; the program passes three cases covering imports/files, streams/events/buffers, and processes/web globals.
- Evidence: `target/verify-kvik/20261208-165725-45888/`; check/test/compat logs are in `/tmp/kvik-51-{check,test,compat}.log` for this machine.
- Release performance benchmarks were not run for this type/build-check refactor. Future runtime rewrites still require their benchmark gates.

---

## Phase 2 — Bun-Style Node Test Migration & Prune Duplicate Crate Tests (~5,500–6,000 LOC)

### Chunk 2.1 — Add upstream Node.js test fetcher & promotion runner (Bun model)
- **Vostro:** `KVIK-59` (blocks `KVIK-52`)
- **Goal:** Build a lightweight script/workflow that fetches official Node.js tests (`test/parallel/test-*.js`, `test/common/*` shim or minimal compat harness) for targeted modules, runs them against `kvik`, and promotes passing tests into kvik's permanent test suite (tracking upstream commit/version).
- **Design notes:**
  - Keep it simple and fast (integrated with `.mise.toml` tasks alongside `mise run compat -- --expect`).
  - Document the workflow for importing a Node test, verifying it passes on kvik, and promoting it to permanent tests.
- **Verification:** Script runs cleanly, promotes at least one batch of upstream Node tests, and `mise run compat -- --expect` passes.

### Chunk 2.2 — Retire golden-snapshot harnesses & prune duplicate crate tests
- **Vostro:** `KVIK-52` (blocked by `KVIK-59`)
- **Estimated savings:** ~5,500–6,000 LOC (incl. 2,186 LOC of `expected.json`)
- **Changes:**
  1. **`crates/kvik-node/tests/conformance/` (2,826 LOC):** Audit `cases.ts` (1,173 LOC) against `compat/builtins/` + promoted Node tests; migrate any unique edge cases (encoding aliases, malformed hex/base64, buffer bounds, `EventEmitter` edge cases), then delete `cases.ts`, `expected.json` (1,584), `generate.ts`, `conformance.rs`.
  2. **`crates/kvik-web/tests/inspect/` (887 LOC):** Migrate any unique `inspect` edge cases into `compat/builtins/` or promoted Node tests, then delete `cases.ts` (220), `expected.json` (602), `generate.ts` (26), `inspect.rs` (39).
  3. **`crates/kvik-fs/tests/` (~550 LOC):** Prune `tests/scripts/{behaviors,arguments,failures}.{js,expected}` and `tests/files.rs` duplicates of the 14 `compat/builtins/fs-*.js` tests. Keep `cp` edge cases, `FileHandle` ordering, `natives.rs`, and unit tests.
  4. **`crates/kvik-engine/tests/` (~1,050 LOC):** Trim `event_loop.rs` (721), `modules.rs` (692), `values.rs` (475), `engine.rs` (256) where they duplicate `compat/builtins/`. **Keep** Rust-only invariants: cross-thread `Completion`, `Hold` waker, `depth` re-entrancy guard, `Code::bytecode` roundtrip, native module error cleanup, `import_sync` cycle/TLA C-guard, allocator/leak/finalizer/surrogate/interrupt safety tests.
  5. **`crates/kvik-cli/tests/run.rs` (~650 LOC):** Prune stdio/module/exit/timer duplicates of `compat/builtins/`. **Keep** CLI arg parsing, `--help`/`--version`, missing file, `kvik test` exit codes, POSIX signal/orphaned-group edge cases, `tests/compile.rs`, and `tests/terminal.rs`.
- **Verification:** `mise run check`, `mise run test`, `mise run compat -- --expect` (no regression).

---

## Phase 3 — Simplify & Deduplicate TypeScript Runtime Modules (~4,200–4,800 LOC)

### Chunk 3.1 — Simplify `crates/kvik-node/modules/node/stream.ts` (~900–1,100 LOC)
- **Vostro:** `KVIK-53`
- **Target:** `crates/kvik-node/modules/node/stream.ts` (2,746 LOC → ~1,650–1,800 LOC).
- **Concrete cuts:**
  1. Delete duplicate `Decoder` class (`stream.ts:28-68`, 41 LOC) and import `StringDecoder` from `node:string_decoder`.
  2. Replace hand-rolled async iterator state machine (`iterate`, `stream.ts:1055-1216`, 162 LOC) with a concise `async function*` over `readable` + `finished` + `try/finally` (~35 LOC).
  3. Collapse verbose `Object.defineProperties` getters/setters and redundant internal interfaces (`Streaming`, `Reading`, `Writing`, `Transforming`, `Loose`, `Options`) (~150 LOC).
  4. Tighten `pipelineOf` / `finished` / single-use `is*` predicates (`stream.ts:2139-2670`, 532 LOC) (~200–250 LOC).
  5. Compact `Readable` / `Writable` redundant state helpers (`maybeReadMore`/`readMore`, `emitReadable`/`emitReadableNow`, `endReadable`/`endReadableNow`, `afterWriteTick`/`afterWrite`) (~300–450 LOC).
- **Invariants to preserve:** `_readableState`, `_writableState`, `Readable.call(this)` old-style subclassing, backpressure/`drain`, `finished`, `pipeline` (including async generators & Promise sinks), `Transform`/`flush`/`objectMode`, `setEncoding`, and `Readable` operators (`map`, `filter`, `drop`, `take`, `reduce`, `toArray`).
- **Verification:** `compat/builtins/stream-*.js`, `process-stdio-streams.js`, `fs-streams.js`, `readline-interface.js`, and packages (`execa`, `tar`, `fast-glob`, `chokidar`, `zx`).

### Chunk 3.2 — Deduplicate `kvik-node` `path`, `readline`, `deep_equal`, `util`, `assert`, `events`, `parse_args`, and JSDoc (~1,700–2,000 LOC)
- **Vostro:** `KVIK-54`
- **Concrete cuts:**
  1. **Unify `path_win32.ts` (499) + `path/posix.ts` (330) → ~360 LOC (−490 LOC):** Delete duplicate char-code `relative` loop in `path_win32.ts:256-306` (keep `relativeBySegments`), simplify `basename`, and share one parameterized core `(sep, isSep, rootEndOf)` for `normalizeString`, `dirname`, `basename`, `extname`, `parse`, `format`.
  2. **Trim `readline` suite (1,745 → ~1,300 LOC, −450 LOC):** Deduplicate `readline.ts` (184) & `readline/promises.ts` (138), remove unused multiline editor branches (`#multilineMove`, `MULTILINE_PROMPT`, `ttyWriteDumb`), compact `KEY_NAMES`/`emitKeys`/`readline_interface.ts`. Preserve `readline-interface.js` + `prompts`/`enquirer`/`clack-prompts`.
  3. **Deduplicate `deep_equal.ts` (353) vs `util.ts` (625) (−120 LOC):** Reuse `util.types` instead of copy-pasting 15 brand-check getters (`deep_equal.ts:44-105`), make typed-array checks table-driven in `util.ts:516-600`.
  4. **Compact `assert.ts` (743), `events.ts` (496), `parse_args.ts` (319), `src/system.rs` (333) (−250–350 LOC):** Preserve `assert-messages.js` Myers diff & source extraction.
  5. **Strip redundant `@param`/`@returns` JSDoc** across `kvik-node/modules/` (915 comment lines → −500–600 LOC).
- **Verification:** `mise run check`, `mise run test`, `mise run compat -- --expect`.

### Chunk 3.3 — Unify `kvik-fs` sync/async wrappers & simplify `cp.ts` (~600–700 LOC)
- **Vostro:** `KVIK-55`
- **Concrete cuts:**
  1. Unify the 29 duplicated sync/async wrappers across `crates/kvik-fs/modules/node/fs.ts` (468) and `crates/kvik-fs/modules/internal/fs/async.ts` (297) via a table/factory without allocating Promises on the sync path (−250–300 LOC). Collapse the 75-line `export default { ... }` in `fs.ts` and `promises.ts`.
  2. Simplify `crates/kvik-fs/modules/internal/fs/cp.ts` (371 LOC): replace generator-based `Plan<T>` coroutine driver or move recursive copy into Rust `operations!` (with JS `filter` fallback), preserving all `ERR_FS_CP_*` codes (−150–220 LOC, and faster).
  3. Trim verbose JSDoc and duplicated `Stats`/`Dirent` `is*()` methods in `crates/kvik-fs/modules/internal/fs/core.ts` (770 LOC) (−120–180 LOC).
- **Verification:** `mise run check`, `mise run test`, `mise run compat -- --expect` (all 14 `fs-*` cases), `mise run bench-engine` (`fs-sync`, `fs-async`).

### Chunk 3.4 — Simplify `kvik-web`, `kvik-fetch`, `kvik-process`, `kvik-net`, and `kvik-test` TS modules (~1,100–1,350 LOC)
- **Vostro:** `KVIK-56`
- **Concrete cuts:**
  1. **`kvik-web` (~450–600 LOC):** Strip verbose JSDoc & compact helpers in `inspect.ts` (877 LOC); replace `WeakMap`+`stateOf` boilerplate with `#private` fields in `events.ts` (518 LOC) and `url.ts` (345 LOC).
  2. **`kvik-fetch` (~100–150 LOC):** Replace `WeakMap`+`includeBody` boilerplate with `#private` fields and a shared `BodyBase` superclass in `fetch.ts` (675 LOC) and `headers.ts` (182 LOC).
  3. **`kvik-process` (~280–350 LOC):** Deduplicate `normalizeSpawnArguments`/`normalizeExecFileArgs`/`normalizeExecArgs` and `execFileSync`/`execSync` in `child_process.ts` (692 LOC); simplify V8 `describe()` in `core.ts` (491 LOC, verify `process-unhandled-reason.js`); compact legacy terminal color tables in `tty.ts` (309 LOC).
  4. **`kvik-test` (~350–450 LOC):** Replace hardcoded `ASSERTIONS` loop in `harness.ts` (940 LOC) with a small `Proxy` over `node:assert`, simplify `TestContext`/`SuiteContext`, trim JSDoc in `harness.ts`/`report.ts`, and reuse `path.matchesGlob` instead of hand-rolled `globPattern` in `cli.ts` (338 LOC).
  5. **`kvik-net` (~40–60 LOC):** Compact `isIPv4`/`isIPv6` and minor boilerplate in `net.ts` (561 LOC).
- **Verification:** `mise run check`, `mise run test`, `mise run compat -- --expect`.

---

## Phase 4 — Simplify Rust Internals (~1,600–2,000 LOC)

### Chunk 4.1 — Simplify `kvik-http` (~1,200–1,450 LOC; coordinate with `KVIK-20`)
- **Vostro:** `KVIK-57`
- **Target:** `crates/kvik-http/` (`src/lib.rs` 746, `src/testing.rs` 199, `src/tests.rs` 813 = 1,758 LOC).
- **Changes:**
  - Replace hand-rolled HTTP/1.1 connection pool, Happy Eyeballs race, and custom `Body::poll_chunk` plumbing with `hyper-util`'s standard pooled client (already in `dependencies.txt`), or streamline into a minimal client without duplicating `kvik-fetch` error wrappers.
  - Prune `src/testing.rs` (199) and `src/tests.rs` (813) where covered by `kvik-fetch` and `compat/builtins/{fetch-bodies,fetch-network-errors,web-fetch-errors}.js`.
  - **Performance gate (`KVIK-20`):** Benchmark `mise run bench-runtimes` (`fetch`) before and after — must not regress from the 12.5 ms wall / 5.5 MB baseline.
- **Verification:** `mise run check`, `mise run test`, `mise run compat -- --expect`, `mise run bench-runtimes`.

### Chunk 4.2 — Remove dead unused Rust APIs & compact `kvik-core/src/json.rs` (~400–470 LOC)
- **Vostro:** `KVIK-58`
- **Concrete cuts:**
  1. **Dead public APIs with 0 callers outside unit tests (~220 LOC):**
     - `kvik-engine`: `Ctx::run_main`, `Engine::run_gc`, `Value::is_same`, `Uint8Array::copy_from`, `Engine::run_job`.
     - `kvik-core`: `Runtime::set_deadline` + `deadline` field, `Runtime::set_console_function` + `Reporter::set_console` + `ConsoleFunction` indirection, unused `Runtime::app_data` (verify callers first).
  2. **`crates/kvik-core/src/json.rs` (264 LOC → ~0–80 LOC):** Replace or compact the hand-rolled order-preserving JSON parser (used only for `package.json` in `resolve.rs`) without adding new dependencies and keeping `kvik compile` working cleanly.
- **Verification:** `mise run check`, `mise run test`, `mise run compat -- --expect`, `mise run bench-engine`.

---

## Summary of Expected Savings

| Phase | Chunks | Est. LOC Saved |
| --- | --- | ---: |
| Phase 1: Delete internal `.d.ts` duplicates & `check_declarations` | 1.1 | ~3,430 |
| Phase 2: Bun-style Node test runner + prune duplicate crate tests | 2.1, 2.2 | ~5,500–6,000 |
| Phase 3: Simplify & deduplicate TS runtime modules | 3.1, 3.2, 3.3, 3.4 | ~4,200–4,800 |
| Phase 4: Simplify Rust internals (`kvik-http`, dead APIs, `json.rs`) | 4.1, 4.2 | ~1,600–2,000 |
| **Total** | **9 chunks** | **~14,730–16,230 (~30–33%+)** |
