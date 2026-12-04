/**
 * Compare kvik with Node, Bun, and Deno on the work of a CLI: the start, files, child processes, fetch, and pure
 * computation, then the size of each binary and of a compiled hello. Each case checks that the four runtimes print the
 * same output. hyperfine 2 measures the wall time, the CPU time, and the peak memory of each run: 3 warmups, 20 runs,
 * the median. `mise run bench-runtimes` builds kvik and pins the runtimes; see docs/benchmarks.md.
 *
 * Environment: KVIK, NODE, BUN, and DENO name the binaries, else each one comes from PATH. The runs work in
 * target/bench-runtimes: Bun reads the folders above its working folder, and the crowded temporary folder of macOS
 * doubles its start.
 */

import { mkdir, readTextFile, remove, stat } from "kvik:fs";
import { Command, env } from "kvik:process";

const folder = import.meta.dirname as string;
const work = `${folder}/../../target/bench-runtimes`;
const decoder = new TextDecoder();

/**
 * The stdout of `command` with `args` in the work folder.
 *
 * @param {string} command The program.
 * @param {string[]} args Its arguments.
 * @returns {Promise<string>} Its stdout, trimmed.
 */
async function output(command: string, args: string[]): Promise<string> {
  const result = await new Command(command, { args, cwd: work }).output();
  if (!result.success) throw new Error(`${command} ${args.join(" ")} failed: ${decoder.decode(result.stderr)}`);
  return decoder.decode(result.stdout).trim();
}

/**
 * The path of `name`: the variable `variable`, else the program of PATH.
 *
 * @param {string} variable The variable of the environment.
 * @param {string} name The program.
 * @returns {Promise<string>} Its path.
 */
async function binary(variable: string, name: string): Promise<string> {
  return env.get(variable) ?? (await output("/bin/sh", ["-c", `command -v ${name}`]));
}

await remove(work, { recursive: true }).catch(() => {});
await mkdir(work, { recursive: true });
const kvik = await binary("KVIK", "kvik");
const node = await binary("NODE", "node");
const bun = await binary("BUN", "bun");
const deno = await binary("DENO", "deno");

/** The command line of each runtime for one case. */
type Case = Record<"kvik" | "node" | "bun" | "deno", string[]>;

/**
 * The commands of a script that each runtime runs as it is.
 *
 * @param {string} name The script without its extension; Node gets the `.mjs` copy.
 * @returns {Case} The commands.
 */
function same(name: string): Case {
  return {
    kvik: [kvik, "run", `${folder}/${name}.js`],
    node: [node, `${folder}/${name}.mjs`],
    bun: [bun, `${folder}/${name}.js`],
    deno: [deno, "run", "-A", `${folder}/${name}.js`],
  };
}

/**
 * The commands of a case whose script differs for each runtime, as its API does. Bun runs the Node script.
 *
 * @param {string} name The case: the scripts are `<name>-kvik.js`, `<name>-node.mjs`, and `<name>-deno.js`.
 * @returns {Case} The commands.
 */
function own(name: string): Case {
  return {
    kvik: [kvik, "run", `${folder}/${name}-kvik.js`],
    node: [node, `${folder}/${name}-node.mjs`],
    bun: [bun, `${folder}/${name}-node.mjs`],
    deno: [deno, "run", "-A", `${folder}/${name}-deno.js`],
  };
}

const cases: Record<string, Case> = {
  "hello (JS)": same("hello"),
  "hello (TS)": {
    kvik: [kvik, "run", `${folder}/hello.ts`],
    node: [node, `${folder}/hello.ts`],
    bun: [bun, `${folder}/hello.ts`],
    deno: [deno, "run", "-A", `${folder}/hello.ts`],
  },
  "read a 1 MB file x50": own("fs"),
  "spawn a process x20": own("spawn"),
  "fetch x100 (local HTTP)": same("fetch"),
  "JSON 10k objects x20": same("json"),
  "CPU mix (fib, strings, Map, sort)": same("cpu"),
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
  const runs = JSON.parse(await readTextFile(report)).results[0].measurements;
  const median = (key: string): number => {
    const values = runs.map((run: Record<string, { value: number }>) => run[key].value).sort((a: number, b: number) => a - b);
    return values[Math.floor(values.length / 2)];
  };
  return [median("time_wall_clock") * 1000, median("time_cpu") * 1000, median("memory_peak_resident") / 1048576];
}

const server = new Command(node, { args: [`${folder}/server.mjs`], stdout: "null" }).spawn();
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
    (await output(deno, ["--version"])).split(" ").slice(0, 2).join(" "),
  ];
  console.log(`${versions.join(", ")}. Median of 20 runs (hyperfine), wall ms / CPU ms / peak MB.\n`);
  console.log("| Case | kvik | Bun | Deno | Node |\n| --- | --- | --- | --- | --- |");
  for (const [name, commands] of Object.entries(cases)) {
    const outputs = new Set<string>();
    for (const command of Object.values(commands)) outputs.add(await output(command[0], command.slice(1)));
    if (outputs.size !== 1) throw new Error(`the runtimes print different outputs for ${name}: ${[...outputs].join(" / ")}`);
    const cells: string[] = [];
    for (const runtime of ["kvik", "bun", "deno", "node"] as const) {
      const [wall, cpu, memory] = await measure(commands[runtime]);
      cells.push(`${wall.toFixed(1)} / ${cpu.toFixed(1)} / ${memory.toFixed(1)}`);
    }
    console.log(`| ${name} | ${cells.join(" | ")} |`);
  }

  await output(kvik, ["compile", "-o", "hello-kvik", `${folder}/hello.js`]);
  await output(bun, ["build", "--compile", `${folder}/hello.js`, "--outfile", "hello-bun"]);
  await output(deno, ["compile", "-A", "-o", "hello-deno", `${folder}/hello.js`]);
  const megabytes = async (path: string): Promise<string> => ((await stat(path)).size / 1048576).toFixed(1);
  console.log("\n| Size MB | kvik | Bun | Deno | Node |\n| --- | --- | --- | --- | --- |");
  console.log(
    `| Runtime binary | ${await megabytes(kvik)} | ${await megabytes(bun)} | ${await megabytes(deno)} | ${await megabytes(node)} |`,
  );
  console.log(
    `| Compiled hello | ${await megabytes(`${work}/hello-kvik`)} | ${await megabytes(`${work}/hello-bun`)} | ${await megabytes(`${work}/hello-deno`)} | - |`,
  );
} finally {
  server.kill();
}
