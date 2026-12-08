---
title: Benchmarks
description: See how kvik compares on startup, files, processes, HTTP, memory, and binary size.
---

# Benchmarks

Fast starts for short-lived commands. A small footprint for the tools you keep running. These measurements compare kvik, Bun, Deno, and Node.js on the work of a CLI.

## Time, memory, and size

Choose **elapsed time** to see how long a task takes, or **peak memory** to compare its footprint. The binary-size charts stay in MiB.

<BenchmarkResults />

On elapsed time, kvik leads the startup, file-read, and process cases in this run. Bun leads the HTTP and computation cases. Match the runtime to the work your tool does.

## Method

These are end-to-end process measurements, including startup and shutdown, on one macOS arm64 machine. They describe these workloads, not a performance guarantee for every program.

The suite uses release builds and hyperfine 2, with 3 warmups and 20 runs per measurement. It checks that all four runtimes print the same output before measuring.

- **Startup:** run a script that prints `hello`, in JavaScript and TypeScript.
- **Files:** read the same 1 MB file 50 times with `node:fs` on kvik, Bun, and Node.js. Deno uses its own file API.
- **Processes:** start and wait for 20 child processes with `node:child_process` on kvik, Bun, and Node.js. Deno uses its own process API.
- **HTTP:** make 100 requests to a local Node.js HTTP server, without an external network.
- **JSON and CPU:** run the same JSON, Fibonacci, string, Map, and sort scripts on each runtime.
- **Size:** measure the runtime binary and a compiled hello program, not a compressed download.

The charts show median elapsed time or median peak resident memory. Size and memory use MiB (1,048,576 bytes). **Not measured** means no result is available, not zero.

Deno's file and process cases compare the same task through different APIs. The processes run in `target/bench-runtimes`: Bun scans parent folders, and a crowded macOS temporary folder changed its startup time in earlier measurements.

The JSON result is sensitive to the process environment. The historical measurements record two timing paths, so a change in that case needs further investigation before it counts as an improvement.

[Download the raw measurements](/benchmarks.txt), including CPU time.

## Reproduce

Install the repository's [mise](https://mise.jdx.dev/) tools, a C toolchain, and [hyperfine 2](https://github.com/sharkdp/hyperfine). To rerun the recorded revision, use a separate worktree:

```sh
git worktree add ../kvik-bench be58d958
cd ../kvik-bench
mise trust
mise run bench-runtimes
```

The task builds a release kvik and uses pinned Node.js, Bun, and Deno versions. Keep the output, exact kvik commit, machine, runtime versions, and system load with any new results.

- [Benchmark source](https://github.com/lostcoords/kvik/tree/be58d958/benchmarks/runtimes)
- [Recorded measurements and profiling notes](https://github.com/lostcoords/kvik/blob/be58d958/docs/benchmarks.md)
