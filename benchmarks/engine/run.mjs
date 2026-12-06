/**
 * Time the hot paths of the engine inside each script: native calls, strings, sync and async files, promise jobs, and
 * pure JavaScript. Each script prints `<case> <milliseconds>` lines. The runner runs each script `--runs` times on
 * each binary, alternating between them, and prints the median and the range of each case.
 *
 * Environment: KVIK names the kvik under test, KVIK_BEFORE an optional kvik to compare with, and NODE the Node
 * reference (else `node` of PATH). `mise run bench-engine` builds a release kvik first; see docs/benchmarks.md.
 */

import { execFileSync } from "node:child_process";
import { readdirSync } from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const folder = import.meta.dirname;
const options = parseArgs({ options: { runs: { type: "string", default: "5" }, filter: { type: "string", default: "" } } });
const runs = Number(options.values.runs);
const scripts = readdirSync(folder).filter((name) => name.endsWith(".js") && name.includes(options.values.filter));

/** The binaries to compare, in the column order of the table. */
const binaries = [];
if (process.env.KVIK_BEFORE) binaries.push({ name: "before", command: [process.env.KVIK_BEFORE, "run"] });
binaries.push({ name: process.env.KVIK_BEFORE ? "after" : "kvik", command: [process.env.KVIK ?? "kvik", "run"] });
binaries.push({ name: "node", command: [process.env.NODE ?? "node"] });

/**
 * The timings that one run of `script` on `binary` prints.
 *
 * @param {{ command: string[] }} binary The runtime.
 * @param {string} script The file name of the script.
 * @returns {Map<string, number>} The milliseconds of each case.
 */
function run(binary, script) {
  const output = execFileSync(binary.command[0], [...binary.command.slice(1), path.join(folder, script)], {
    encoding: "utf8",
    maxBuffer: 1 << 20,
  });
  const timings = new Map();
  for (const line of output.trim().split("\n")) {
    const cut = line.lastIndexOf(" ");
    timings.set(line.slice(0, cut), Number(line.slice(cut + 1)));
  }
  return timings;
}

/**
 * The median and the range of `values`, as table text.
 *
 * @param {number[]} values The milliseconds of the runs.
 * @returns {{ median: number, text: string }} The median, and its text with the range.
 */
function summary(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)];
  return { median, text: `${median.toFixed(0)} (${sorted[0].toFixed(0)}–${sorted.at(-1).toFixed(0)})` };
}

const results = new Map();
for (const script of scripts) {
  for (let round = 0; round < runs; round++) {
    for (const binary of binaries) {
      for (const [name, ms] of run(binary, script)) {
        const key = `${name}\u0000${binary.name}`;
        results.set(key, [...(results.get(key) ?? []), ms]);
      }
    }
  }
}

const cases = [...new Set([...results.keys()].map((key) => key.split("\u0000")[0]))];
const header = ["case", ...binaries.map((binary) => `${binary.name} ms`)];
if (process.env.KVIK_BEFORE) header.push("after / before");
console.log(`| ${header.join(" | ")} |`);
console.log(`| ${header.map(() => "---").join(" | ")} |`);
for (const name of cases) {
  const cells = binaries.map((binary) => summary(results.get(`${name}\u0000${binary.name}`) ?? [NaN]));
  const row = [name, ...cells.map((cell) => cell.text)];
  if (process.env.KVIK_BEFORE) row.push(`${(cells[1].median / cells[0].median).toFixed(2)}×`);
  console.log(`| ${row.join(" | ")} |`);
}
