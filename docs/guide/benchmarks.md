---
title: Benchmarks
description: Compare kvik, Bun, Deno, and Node.js on startup, files, processes, fetch, computation, memory, and binary size.
---

# Benchmarks

For scripts and command-line tools, startup time and memory are part of the workload. These measurements compare kvik, Bun, Deno, and Node.js on small programs that do the work of a CLI.

## At a glance

<Benchmarks />

## Full results

<BenchmarkResults />

System load was not recorded for this run.

The charts and tables use the same recorded dataset. They describe this machine and these workloads, not a performance guarantee for every program.

## Method

The suite uses release builds and hyperfine 2. Each case checks that all four runtimes print the same output before measuring. Each measurement has 3 warmups and 20 runs; the tables report the median wall time, CPU time, and peak resident memory.

- **Startup:** run a script that prints `hello`, in JavaScript and TypeScript.
- **Files:** read the same 1 MB file 50 times with `node:fs` on kvik, Bun, and Node.js. Deno uses its own file API.
- **Processes:** start and wait for 20 child processes with `node:child_process` on kvik, Bun, and Node.js. Deno uses its own process API.
- **Fetch:** make 100 requests to a local Node.js HTTP server. This measures the client without an external network.
- **JSON and CPU:** run the same JSON, Fibonacci, string, Map, and sort scripts on each runtime.
- **Size:** measure the runtime binary and a compiled hello program, not a compressed download. Sizes and memory use MiB (1,048,576 bytes).

The processes run in `target/bench-runtimes`. The working directory matters: Bun scans parent folders, and a crowded macOS temporary folder changed its startup time in earlier measurements.

## Read the results

kvik is built for fast startup times, a small footprint, and tools that work with files, processes, networks, and the terminal.

The full results also show the trade-offs. Bun leads the fetch case in this dataset. QuickJS-NG is an interpreter; sustained computation and JSON processing are slower here than on the JIT-based engines in the other runtimes.

The JSON result is sensitive to the process environment in QuickJS-NG. The historical measurements record two timing paths, so do not treat a small change in that case as evidence of a runtime improvement without further investigation.

These are end-to-end process measurements, not isolated API timings. They include startup and shutdown. Deno's file and process cases use different APIs, so those cases compare a task rather than identical source code.

## Reproduce

Install the repository's [mise](https://mise.jdx.dev/) tools, a C toolchain, and [hyperfine 2](https://github.com/sharkdp/hyperfine). From the repository root:

```sh
mise run bench-runtimes
```

The task builds a release kvik and uses pinned Node.js, Bun, and Deno versions. It writes a Markdown results table to stdout. Keep the exact kvik commit, machine, runtime versions, and system load with any new results.

- [Benchmark source](https://github.com/lostcoords/kvik/tree/main/benchmarks/runtimes)
- [Recorded measurements and profiling notes](https://github.com/lostcoords/kvik/blob/main/docs/benchmarks.md)
