// Recorded by mise run bench-runtimes. Values are wall ms, CPU ms, and peak MiB.
export const benchmark = {
  date: "2026-12-08",
  commit: "be58d958",
  machine: "macOS arm64 · 8 cores",
  runs: 20,
  warmups: 3,
  versions: { kvik: "0.1.0-dev", Bun: "1.4.4", Deno: "2.9.8", "Node.js": "26.10.0" },
  cases: [
    {
      name: "hello (JS)",
      title: "Start a JavaScript script",
      values: [
        [3.9, 3.4, 5.0],
        [5.3, 4.4, 9.3],
        [9.0, 10.7, 19.0],
        [29.1, 28.5, 50.2],
      ],
    },
    {
      name: "hello (TS)",
      title: "Start a TypeScript script",
      values: [
        [3.2, 2.7, 4.3],
        [5.4, 4.6, 9.4],
        [8.8, 10.7, 19.0],
        [49.7, 57.5, 75.0],
      ],
    },
    {
      name: "read a 1 MB file x50",
      title: "Read a 1 MB file ×50",
      values: [
        [14.6, 14.1, 8.3],
        [16.8, 17.6, 37.9],
        [33.9, 36.2, 27.7],
        [42.4, 47.3, 69.9],
      ],
    },
    {
      name: "spawn a process x20",
      title: "Spawn a process ×20",
      values: [
        [27.4, 26.4, 6.6],
        [34.5, 37.0, 22.2],
        [31.2, 32.1, 24.1],
        [53.2, 55.5, 56.0],
      ],
    },
    {
      name: "fetch x100 (local HTTP)",
      title: "Fetch ×100 (local HTTP)",
      values: [
        [13.6, 11.3, 5.9],
        [11.0, 8.5, 14.1],
        [20.6, 22.1, 27.7],
        [74.7, 106.8, 89.4],
      ],
    },
    {
      name: "JSON 10k objects x20",
      title: "JSON: 10k objects ×20",
      values: [
        [306.4, 305.6, 16.5],
        [45.6, 48.8, 33.7],
        [72.6, 76.9, 48.0],
        [90.8, 92.9, 77.2],
      ],
    },
    {
      name: "CPU mix (fib, strings, Map, sort)",
      title: "CPU mix: fib, strings, Map, sort",
      values: [
        [139.6, 138.7, 42.2],
        [53.7, 67.0, 74.5],
        [81.9, 86.8, 74.2],
        [101.2, 104.1, 104.9],
      ],
    },
  ],
  sizes: [
    { name: "Runtime binary", title: "Runtime binary size", values: [7.5, 84.6, 77.8, 140.1] },
    { name: "Compiled hello", title: "Compiled hello", values: [7.4, 85.0, 65.1, null] },
  ],
};

export const runtimes = Object.keys(benchmark.versions);

export const metrics = {
  elapsed: { label: "Elapsed time", unit: "ms", column: 0 },
  memory: { label: "Peak memory", unit: "MiB", column: 2 },
  size: { label: "Binary size", unit: "MiB" },
};
