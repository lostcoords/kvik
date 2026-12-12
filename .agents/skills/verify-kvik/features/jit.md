# The JIT

Hot functions of a numeric subset run as machine code (`crates/kvik-engine-sys/jit/`). The rules of when and how much
it compiles are the "policy" in the comment at the top of `jit/compile.c`: read it before a change to the JIT, and
update it with any change of a limit.

## Sub-features

- `jit-same` gives the output of Node, with the JIT on and with `--jitless`.
- `jit-compiles` compiles the function that the change is for: `KVIK_JIT_LOG=1` logs `compiled <name>`, and
  `--jit-report` no longer lists it.
- `jit-report` names the hot functions that stay in the interpreter, each with its reason.

## How to get to it (user POV)

- `kvik main.ts`, `kvik --jitless main.ts`, `kvik --jit-report main.ts`.

## Driving it with verify-kvik

Preconditions: a release build for timings (`mise exec -- cargo build --release -p kvik-cli`); `$V build` is enough for
the rest.

- **Same output.** Write the case, then compare the three runs:
  ```sh
  W=$($V workdir jit)
  cat >"$W/main.mjs" <<'EOF'
  function sum(a, n) { let s = 0; for (let i = 0; i < n; i++) s += a[i & 7] * i; return s }
  const a = new Float64Array(8).fill(1.5)
  let t = 0
  for (let k = 0; k < 1000; k++) t += sum(a, 100)
  console.log(t)
  EOF
  $V drive jit-on --expect-code 0 -- kvik main.mjs
  $V drive jit-off --expect-code 0 -- kvik --jitless main.mjs
  ```
  Both print `7425000`, as `node main.mjs` does.
- **Compiled.** `KVIK_JIT_LOG=1 kvik main.mjs` logs `kvik jit: compiled sum (...)` on stderr. `KVIK_JIT_MIN_OPS=0`
  compiles small functions too, as the tests of `crates/kvik-cli/tests/jit.rs` do.
- **Report.** `kvik --jit-report main.mjs`: stderr ends with `kvik jit report: ...` and the top functions in the
  interpreter, each with `not compiled: <reason>`, `dropped: ...`, or `left: <exit reason>`.

## Before calling a JIT change done

- A test in `crates/kvik-cli/tests/jit.rs` with a script of `tests/jit/` whose `.expected` comes from Node 26, run on
  and off. Its log checks (`compiled`, `left`) prove that the code under test compiled and took its exits.
- Break each new guard and each new path on purpose, one at a time (a script that replaces one line of a copy of
  `compile.c`, builds, runs `cargo test --release -p kvik-cli --test tests jit::`, and restores it): a test must fail
  for each break. A break that no output can show (a refusal that only moves where the code leaves) needs no test.
  Rebuild after the last break: the binary in `target/release` is still the broken one.
- A change that must keep what the JIT decides (a refactor, a cleanup): the log of every decision, with the ops,
  registers, and bytes of each compiled function, stays the same. Run `$V jit-log <folder>` with
  `KVIK_BIN=<release kvik of main>`, then with the new release kvik into another folder, and `diff -r` the two: it
  covers each script of `tests/jit` (with the default `KVIK_JIT_MIN_OPS` and with 0) and 30 fuzz programs. Each line
  that differs must be one that the change means to make. A failed build leaves the old binary in place: check that
  `cargo build` passed before you compare.
- The differential fuzzer: `mise run fuzz-jit` (random seeds; CI runs it on Linux x86-64 and arm64). New features
  get new shapes in `tests/jit/fuzz.mjs`, and at least 70% of its functions must compile; check that the functions
  with the new shapes compile too, not only the total.
- A review-only subagent with a clean release binary, the diff, and what was verified (vostro rule m40).
- The speed: `KVIK_BEFORE=<kvik of main> mise run bench-tui` runs the tui examples on both and Node (see
  docs/benchmarks.md). Most examples reach the cap of 60 frames a second, so compare their CPU seconds at equal
  frames. `kvik --jit-report` says where the work of an example runs, and `sample $(pgrep -n -x kvik) 3` (macOS) says
  where its time goes: an example blocked in `write` waits on its terminal, not on the JIT.

## Gotchas

- `--jit-report` counts work (calls and loop iterations), not time.
- The log and the report name a function with no name in the source by the name that its field or method gives it
  (`Function.prototype.name`), else `<anonymous>`. Closures of one function that get different names (made by a
  factory) are rows of their own.
- A function compiles at its second call. A hot loop of code that the interpreter runs (a top level, a function
  outside the subset) compiles by itself after 56 jumps back (OSR), except a for-of loop whose iterator is on the stack
  at its jump back: at the top level, or inside another for-of loop (KVIK-99).
