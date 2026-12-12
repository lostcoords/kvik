/**
 * Compare kvik with Node and Bun on the work of a CLI: the start, files, child processes, fetch, and pure
 * computation, then the size of each binary and of a compiled hello. Each case checks that the three runtimes print the
 * same output. hyperfine 2 measures the wall time, the CPU time, and the peak memory of each run: 3 warmups, 20 runs,
 * the median. `mise run bench-runtimes` builds kvik and pins the runtimes; see docs/benchmarks.md.
 *
 * Environment: KVIK, NODE, and BUN name the binaries, else each one comes from PATH. The runs work in
 * target/bench-runtimes: Bun reads the folders above its working folder, and the crowded temporary folder of macOS
 * doubles its start.
 */

import { execFile, spawn } from "node:child_process";
import { mkdir, readFile, rm, stat } from "node:fs/promises";
import { env } from "node:process";
import { promisify } from "node:util";

const folder = import.meta.dirname as string;
const work = `${folder}/../../target/bench-runtimes`;
const run = promisify(execFile);

/**
 * The stdout of `command` with `args` in the work folder.
 *
 * @param {string} command The program.
 * @param {string[]} args Its arguments.
 * @returns {Promise<string>} Its stdout, trimmed.
 */
async function output(command: string, args: string[]): Promise<string> {
  return (await run(command, args, { cwd: work, maxBuffer: Number.POSITIVE_INFINITY })).stdout.trim();
}

/**
 * The path of `name`: the variable `variable`, else the program of PATH.
 *
 * @param {string} variable The variable of the environment.
 * @param {string} name The program.
 * @returns {Promise<string>} Its path.
 */
async function binary(variable: string, name: string): Promise<string> {
  return env[variable] ?? (await output("/bin/sh", ["-c", `command -v ${name}`]));
}

await rm(work, { recursive: true, force: true });
await mkdir(work, { recursive: true });
const kvik = await binary("KVIK", "kvik");
const node = await binary("NODE", "node");
const bun = await binary("BUN", "bun");

/** The command line of each runtime for one case. */
type Case = Record<"kvik" | "node" | "bun", string[]>;

/**
 * The commands of a script that each runtime runs as it is.
 *
 * @param {string} file The script in this folder.
 * @returns {Case} The commands.
 */
function script(file: string): Case {
  return {
    kvik: [kvik, `${folder}/${file}`],
    node: [node, `${folder}/${file}`],
    bun: [bun, `${folder}/${file}`],
  };
}

const cases: Record<string, Case> = {
  "hello (JS)": script("hello.mjs"),
  "hello (TS)": script("hello.ts"),
  "read a 1 MB file x50": script("fs.mjs"),
  "streams: copy 32 MB, write 100k lines, read both": script("streams.mjs"),
  "spawn a process x20": script("spawn.mjs"),
  "fetch x100 (local HTTP)": script("fetch.mjs"),
  "JSON 10k objects x20": script("json.mjs"),
  "CPU mix (fib, strings, Map, sort)": script("cpu.mjs"),
};

/**
 * The medians of the wall time and the CPU time in milliseconds and of the peak memory in MB of `command`.
 *
 * @param {string[]} command The command line.
 * @returns {Promise<number[]>} Wall, CPU, and memory.
 */
async function measure(command: string[]): Promise<number[]> {
  const report = `${work}/hyperfine.json`;
  await output("hyperfine", ["-N", "--warmup", "3", "--runs", "20", "--export-json", report, command.join(" ")]);
  const runs = JSON.parse(await readFile(report, "utf8")).results[0].measurements;
  const median = (key: string): number => {
    const values = runs.map((run: Record<string, { value: number }>) => run[key].value).sort((a: number, b: number) => a - b);
    return values[Math.floor(values.length / 2)];
  };
  return [median("time_wall_clock") * 1000, median("time_cpu") * 1000, median("memory_peak_resident") / 1048576];
}

const server = spawn(node, [`${folder}/server.mjs`], { stdio: "ignore" });
try {
  for (let tries = 0; ; tries++) {
    try {
      await (await fetch("http://127.0.0.1:8765/")).text();
      break;
    } catch (error) {
      if (tries === 50) throw error;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }

  const versions = [
    await output(kvik, ["--version"]),
    `node ${await output(node, ["--version"])}`,
    `bun ${await output(bun, ["--version"])}`,
  ];
  console.log(`${versions.join(", ")}. Median of 20 runs (hyperfine), wall ms / CPU ms / peak MB.\n`);
  console.log("| Case | kvik | Bun | Node |\n| --- | --- | --- | --- |");
  for (const [name, commands] of Object.entries(cases)) {
    const outputs = new Set<string>();
    for (const command of Object.values(commands)) outputs.add(await output(command[0], command.slice(1)));
    if (outputs.size !== 1) throw new Error(`the runtimes print different outputs for ${name}: ${[...outputs].join(" / ")}`);
    const cells: string[] = [];
    for (const runtime of ["kvik", "bun", "node"] as const) {
      const [wall, cpu, memory] = await measure(commands[runtime]);
      cells.push(`${wall.toFixed(1)} / ${cpu.toFixed(1)} / ${memory.toFixed(1)}`);
    }
    console.log(`| ${name} | ${cells.join(" | ")} |`);
  }

  await output(kvik, ["compile", "-o", "hello-kvik", `${folder}/hello.mjs`]);
  await output(bun, ["build", "--compile", `${folder}/hello.mjs`, "--outfile", "hello-bun"]);
  const megabytes = async (path: string): Promise<string> => ((await stat(path)).size / 1048576).toFixed(1);
  console.log("\n| Size MB | kvik | Bun | Node |\n| --- | --- | --- | --- |");
  console.log(
    `| Runtime binary | ${await megabytes(kvik)} | ${await megabytes(bun)} | ${await megabytes(node)} |`,
  );
  console.log(
    `| Compiled hello | ${await megabytes(`${work}/hello-kvik`)} | ${await megabytes(`${work}/hello-bun`)} | - |`,
  );
} finally {
  server.kill();
}
