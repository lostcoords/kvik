# Kernel spike (KVIK-61)

A measurement, not product code. It is not a member of the workspace, and `mise run check` does not read it.

The kernels of `js/bench.mjs` (fluid `project` and `advect`, shader `plasma` and `torus`, from tui's examples) run on:

| engine | what it is |
| --- | --- |
| `vm` | a typed register interpreter, naive lowering (`src/kernels.rs`) |
| `vm2` | the same interpreter, optimized lowering: integer indexes, fused back edges, hoisted limits, inlining (`src/kernels2.rs`) |
| `th`, `th2` | threaded dispatch of `vm` and `vm2` (`src/threaded.rs`) |
| `jit` | SLJIT, registers in memory (`csrc/jit.c`) |
| `jit2` | SLJIT, linear-scan registers, hot arrays in registers, inline min/max/ToInt32/bit ops (`csrc/jit2.c`) |
| `native` | the kernels in plain Rust, the upper bound (`src/native.rs`) |
| `edge` | min, max, `\|0`, `&`, `\|`, `<<` over 40×40 edge values: `jit2` against the interpreter, and hashes to compare with `js/edge.mjs` |

```sh
mise exec rust@1.100.0 -- cargo build --release
target/release/kernel-spike jit2 9          # name, median ms, checksum
kvik run js/bench.mjs 9                     # the same lines on QuickJS
node js/bench.mjs 9
target/release/kernel-spike edge
diff <(target/release/kernel-spike edge | tail -6) <(kvik run js/edge.mjs)
```

Every engine must print the checksums of `js/bench.mjs`. Results are in KVIK-61. SLJIT is vendored in `sljit/`
(see `sljit/VERSION`).

## Bytecode front end (step 2)

`qjs/front.c` translates the bytecode that QuickJS compiled into the kernel IR and compiles it with `csrc/jit2.c`. It is
a unity build with the vendored quickjs-ng of kvik (`crates/kvik-engine-sys/quickjs`). It runs each kernel of
`js/kernels.mjs` on QuickJS and on the JIT, compares the checksums, and checks that the functions of `K.refused` are
refused.

```sh
./qjs/build.sh && target/qjs/front 5
```
