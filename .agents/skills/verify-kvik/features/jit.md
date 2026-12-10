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
  and off. Break the change on purpose once: the test must fail.
- The differential fuzzer: `mise run fuzz-jit` (random seeds; CI runs it on Linux x86-64 and arm64). New features
  get new shapes in `tests/jit/fuzz.mjs`, and at least 70% of its functions must compile.
- The tui demos, with the JIT of `main` and of the change, alternating, best of 3 (frames in 3 s).

## Gotchas

- `--jit-report` counts work (calls and loop iterations), not time.
- A function compiles at its second call: a script whose hot loop runs once at its top level shows no compiled code.
