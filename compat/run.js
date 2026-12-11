/**
 * The Node compat suite. It runs each case on Node and on kvik, then compares the stdout, the stderr, and the exit
 * code. A case is a script of `builtins/` or `packages/cases/`. The report has one line per case, the causes of the
 * failures, and the pass rate of each layer. See README.md.
 *
 * Usage: node compat/run.js [--filter text] [--expect] [--update-baseline] [--timeout seconds] [--jobs n]
 * [--verbose] [--check-node] [--kvik path] [--node path]
 *
 * Environment: KVIK and NODE name the binaries. The default of kvik is target/debug/kvik.
 */

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const folder = import.meta.dirname;
const root = path.dirname(folder);
const workRoot = path.join(root, "target", "compat");
const baselinePath = path.join(folder, "baseline.txt");

/** The folders of the layers: the name of the layer and the folder of its scripts. */
const layers = [
  { name: "builtins", folder: path.join(folder, "builtins") },
  { name: "node", folder: path.join(folder, "node", "parallel") },
  { name: "packages", folder: path.join(folder, "packages", "cases") },
];

/**
 * The rules that tell why a case fails on kvik, from the most specific to the least. A rule has a pattern for the
 * stderr of kvik and the label of the cause; `$1` in a label is the first group of the pattern.
 */
const causes = [
  [/No such built-in module: (\S+)/, "missing built-in module: $1"],
  [/Cannot find package '[^']+'/, "bare package import (no node_modules resolution)"],
  [/ERR_MODULE_NOT_FOUND|Cannot find module|module not found/i, "module not found"],
  [/process is not defined/, "missing global: process"],
  [/(\w+) is not defined/, "missing global: $1"],
  [/does not provide an export named/, "missing export of a built-in"],
  [/is not a function|is not a constructor|not a function/, "missing function of a built-in"],
];

/**
 * Parse the command line.
 *
 * @returns {import("node:util").ParseArgsResult} The values.
 */
function options() {
  return parseArgs({
    options: {
      filter: { type: "string", multiple: true },
      expect: { type: "boolean", default: false },
      "update-baseline": { type: "boolean", default: false },
      timeout: { type: "string" },
      jobs: { type: "string", default: "4" },
      verbose: { type: "boolean", default: false },
      "check-node": { type: "boolean", default: false },
      kvik: { type: "string" },
      node: { type: "string" },
    },
  }).values;
}

/**
 * Find the cases of a layer, with the directives of their first lines.
 *
 * @param {{ name: string, folder: string }} layer The layer.
 * @returns {object[]} The cases, sorted by name.
 */
function discover(layer) {
  if (!existsSync(layer.folder)) return [];
  const files = readdirSync(layer.folder)
    .filter((file) => file.endsWith(".js") && !file.startsWith("_"))
    .sort();
  return files.map((file) => {
    const source = readFileSync(path.join(layer.folder, file), "utf8");
    const directives = { ignoreStderr: false, exit: 0 };
    for (const line of source.split("\n").slice(0, 8)) {
      const match = /^\/\/ compat: (.*)$/.exec(line);
      if (!match) continue;
      for (const word of match[1].split(/[ ,]+/)) {
        if (word === "ignore-stderr") directives.ignoreStderr = true;
        else if (word.startsWith("exit=")) directives.exit = Number(word.slice(5));
      }
    }
    return {
      name: `${layer.name}/${file.slice(0, -3)}`,
      layer: layer.name,
      file: path.join(layer.folder, file),
      directives,
    };
  });
}

/**
 * Run a program with a timeout in a fresh working folder, and collect its output.
 *
 * @param {string[]} command The program and its arguments.
 * @param {string} work The working folder, which is also its HOME and TMPDIR.
 * @param {number} timeout The limit in milliseconds.
 * @returns {Promise<{ code: number | null, stdout: string, stderr: string, timedOut: boolean }>} The result.
 */
function execute(command, work, timeout) {
  rmSync(work, { recursive: true, force: true });
  mkdirSync(work, { recursive: true });
  return new Promise((resolve) => {
    const environment = {
      PATH: process.env.PATH,
      HOME: work,
      TMPDIR: work,
      LANG: "C.UTF-8",
      TZ: "UTC",
      CI: "1",
    };
    const child = spawn(command[0], command.slice(1), {
      cwd: work,
      env: environment,
      stdio: ["ignore", "pipe", "pipe"],
      detached: true,
    });
    const out = [];
    const err = [];
    let timedOut = false;
    child.stdout.on("data", (chunk) => out.push(chunk));
    child.stderr.on("data", (chunk) => err.push(chunk));
    const timer = setTimeout(() => {
      timedOut = true;
      try {
        process.kill(-child.pid, "SIGKILL");
      } catch {
        child.kill("SIGKILL");
      }
    }, timeout);
    child.on("error", (error) => {
      clearTimeout(timer);
      resolve({ code: null, stdout: "", stderr: String(error), timedOut });
    });
    child.on("close", (code, signal) => {
      clearTimeout(timer);
      // A process group kill can leave a child that holds the pipes: stop it now.
      try {
        process.kill(-child.pid, "SIGKILL");
      } catch {}
      resolve({
        code: code ?? (signal ? 128 : null),
        stdout: Buffer.concat(out).toString("utf8"),
        stderr: Buffer.concat(err).toString("utf8"),
        timedOut,
      });
    });
  });
}

/**
 * Replace what differs for each run with a placeholder: the working folder, the repository, and the process ids.
 *
 * @param {string} text The output.
 * @param {string} work The working folder of the run.
 * @returns {string} The normalized output.
 */
function normalize(text, work) {
  let result = text.replaceAll("\r\n", "\n");
  const works = new Set([work, realpathSync(work)]);
  for (const value of works) result = result.replaceAll(value, "<work>");
  const roots = new Set([root, realpathSync(root)]);
  for (const value of roots) result = result.replaceAll(value, "<root>");
  return result.replace(/\(node:\d+\)/g, "(node:<pid>)");
}

/**
 * The first difference between two outputs, as a short text.
 *
 * @param {string} stream The name of the stream.
 * @param {string} expected The output of Node.
 * @param {string} actual The output of kvik.
 * @returns {string | null} The line number and the two lines, or null when they are equal.
 */
function firstDifference(stream, expected, actual) {
  if (expected === actual) return null;
  const left = expected.split("\n");
  const right = actual.split("\n");
  let index = 0;
  while (index < left.length && index < right.length && left[index] === right[index]) index += 1;
  const show = (/** @type {string | undefined} */ line) =>
    line === undefined ? "<end>" : JSON.stringify(line.slice(0, 100));
  return `${stream}:${index + 1} node=${show(left[index])} kvik=${show(right[index])}`;
}

/**
 * The first useful line of an output.
 *
 * @param {string} text The output.
 * @returns {string} The line, shortened.
 */
function firstLine(text) {
  const line = text.split("\n").find((candidate) => candidate.trim() !== "") ?? "";
  return line.trim().slice(0, 140);
}

/**
 * Why a case fails on kvik.
 *
 * @param {{ code: number | null, stderr: string, timedOut: boolean }} kvik The result of kvik.
 * @returns {string} The label of the cause.
 */
function classify(kvik) {
  if (kvik.timedOut) return "timeout";
  for (const rule of causes) {
    const match = rule[0].exec(kvik.stderr);
    if (match) return rule[1].replace("$1", match[1] ?? "");
  }
  if (kvik.code !== 0) return `other: ${firstLine(kvik.stderr).replace(/\d+/g, "N")}`;
  return "output differs";
}

/**
 * Run one case on both runtimes and compare.
 *
 * @param {object} testCase The case.
 * @param {{ node: string, kvik: string, timeout: number }} config The binaries and the limit.
 * @returns {Promise<object>} The verdict with the detail.
 */
async function runCase(testCase, config) {
  const key = testCase.name.replace("/", "-");
  const nodeWork = path.join(workRoot, "node", key);
  const kvikWork = path.join(workRoot, "kvik", key);
  const timeout = config.timeout ?? (testCase.layer === "packages" ? 60_000 : 20_000);
  const node = await execute([config.node, testCase.file], nodeWork, timeout);
  const kvik = await execute([config.kvik, testCase.file], kvikWork, timeout);
  const wanted = testCase.directives;
  node.stdout = normalize(node.stdout, nodeWork);
  node.stderr = normalize(node.stderr, nodeWork);
  kvik.stdout = normalize(kvik.stdout, kvikWork);
  kvik.stderr = normalize(kvik.stderr, kvikWork);
  // A case that Node itself does not run as written is broken, not a failure of kvik.
  if (node.timedOut || node.code !== wanted.exit) {
    const reason = node.timedOut ? "timeout" : `exit ${node.code}, wanted ${wanted.exit}`;
    return { testCase, status: "broken", detail: `node: ${reason}: ${firstLine(node.stderr)}`, node, kvik };
  }
  let detail = null;
  if (kvik.timedOut) detail = "kvik timed out";
  else if (kvik.code !== node.code) detail = `exit node=${node.code} kvik=${kvik.code}: ${firstLine(kvik.stderr)}`;
  else detail = firstDifference("stdout", node.stdout, kvik.stdout);
  if (detail === null && !wanted.ignoreStderr) detail = firstDifference("stderr", node.stderr, kvik.stderr);
  if (detail === null) return { testCase, status: "pass", detail: "", node, kvik };
  return { testCase, status: "fail", detail, cause: classify(kvik), node, kvik };
}

/**
 * Run a case twice on Node and compare, to find a case whose output is not deterministic.
 *
 * @param {object} testCase The case.
 * @param {{ node: string, timeout?: number }} config The binary and the limit.
 * @returns {Promise<{ testCase: object, status: string, detail: string }>} The verdict.
 */
async function checkNode(testCase, config) {
  const key = testCase.name.replace("/", "-");
  const timeout = config.timeout ?? 60_000;
  const runs = [];
  for (const tag of ["a", "b"]) {
    const work = path.join(workRoot, "check", `${key}-${tag}`);
    const result = await execute([config.node, testCase.file], work, timeout);
    result.stdout = normalize(result.stdout, work);
    result.stderr = normalize(result.stderr, work);
    runs.push(result);
  }
  const wanted = testCase.directives;
  if (runs[0].timedOut || runs[0].code !== wanted.exit) {
    return {
      testCase,
      status: "broken",
      detail: `exit ${runs[0].code}, wanted ${wanted.exit}: ${firstLine(runs[0].stderr)}`,
    };
  }
  const detail =
    firstDifference("stdout", runs[0].stdout, runs[1].stdout) ??
    (wanted.ignoreStderr ? null : firstDifference("stderr", runs[0].stderr, runs[1].stderr)) ??
    (runs[0].code === runs[1].code ? null : `exit ${runs[0].code} then ${runs[1].code}`);
  return detail === null ? { testCase, status: "stable", detail: "" } : { testCase, status: "unstable", detail };
}

/**
 * Run the tasks with at most `limit` at a time, and hand back the promises in order.
 *
 * @template T
 * @param {(() => Promise<T>)[]} tasks The tasks.
 * @param {number} limit The most tasks at once.
 * @returns {Promise<T>[]} The promise of each task.
 */
function pool(tasks, limit) {
  let next = 0;
  let active = 0;
  const handlers = [];
  const promises = tasks.map(
    (_task, index) =>
      new Promise((resolve, reject) => {
        handlers[index] = { resolve, reject };
      }),
  );
  const pump = () => {
    while (active < limit && next < tasks.length) {
      const index = next;
      next += 1;
      active += 1;
      tasks[index]()
        .then(handlers[index].resolve, handlers[index].reject)
        .finally(() => {
          active -= 1;
          pump();
        });
    }
  };
  pump();
  return promises;
}

/**
 * Read the baseline: the status of each case when it was recorded.
 *
 * @returns {Map<string, string>} The status by case name.
 */
function readBaseline() {
  const result = new Map();
  if (!existsSync(baselinePath)) return result;
  for (const line of readFileSync(baselinePath, "utf8").split("\n")) {
    const match = /^(pass|fail) (\S+)$/.exec(line);
    if (match) result.set(match[2], match[1]);
  }
  return result;
}

/**
 * Write the baseline sorted, with the pass rate of each layer on top.
 *
 * @param {Map<string, string>} statuses The status by case name.
 */
function writeBaseline(statuses) {
  const names = [...statuses.keys()].sort();
  const lines = ["# The result of each case when it was recorded. `mise run compat -- --update-baseline` rewrites it."];
  for (const layer of layers) {
    const own = names.filter((name) => name.startsWith(`${layer.name}/`));
    const passing = own.filter((name) => statuses.get(name) === "pass").length;
    lines.push(`# ${layer.name}: ${passing}/${own.length}`);
  }
  for (const name of names) lines.push(`${statuses.get(name)} ${name}`);
  writeFileSync(baselinePath, `${lines.join("\n")}\n`);
}

/**
 * The percentage with one decimal.
 *
 * @param {number} part The count.
 * @param {number} whole The total.
 * @returns {string} The text.
 */
function percent(part, whole) {
  return whole === 0 ? "n/a" : `${((100 * part) / whole).toFixed(1)}%`;
}

const values = options();
const config = {
  node: values.node ?? process.env.NODE ?? "node",
  kvik: values.kvik ?? process.env.KVIK ?? path.join(root, "target", "debug", "kvik"),
  timeout: values.timeout === undefined ? undefined : Number(values.timeout) * 1000,
};
if (!existsSync(config.kvik)) {
  console.error(`kvik not found at ${config.kvik}: run cargo build -p kvik-cli or pass --kvik.`);
  process.exit(2);
}
if (!existsSync(path.join(folder, "packages", "node_modules"))) {
  console.error("compat/packages/node_modules is missing: run npm ci --ignore-scripts in compat/packages.");
}

const filters = values.filter ?? [];
const cases = layers
  .flatMap(discover)
  .filter((testCase) => filters.length === 0 || filters.some((text) => testCase.name.includes(text)));
if (values["check-node"]) {
  const checks = await Promise.all(
    pool(
      cases.map((testCase) => () => checkNode(testCase, config)),
      Number(values.jobs),
    ),
  );
  for (const check of checks)
    console.log(`${check.status.toUpperCase().padEnd(8)} ${check.testCase.name}  ${check.detail}`);
  process.exit(checks.every((check) => check.status === "stable") ? 0 : 1);
}
const promises = pool(
  cases.map((testCase) => () => runCase(testCase, config)),
  Number(values.jobs),
);

const verdicts = [];
for (const promise of promises) {
  const verdict = await promise;
  verdicts.push(verdict);
  const label = verdict.status.toUpperCase().padEnd(6);
  console.log(`${label} ${verdict.testCase.name}${verdict.detail ? `  ${verdict.detail}` : ""}`);
  if (values.verbose && verdict.status !== "pass") {
    console.log(`  node stdout:\n${verdict.node.stdout}\n  kvik stdout:\n${verdict.kvik.stdout}`);
    console.log(`  node stderr:\n${verdict.node.stderr}\n  kvik stderr:\n${verdict.kvik.stderr}`);
  }
}

console.log("");
const failed = verdicts.filter((verdict) => verdict.status === "fail");
if (failed.length > 0) {
  const counts = new Map();
  for (const verdict of failed) counts.set(verdict.cause, (counts.get(verdict.cause) ?? 0) + 1);
  console.log("Failure causes:");
  for (const entry of [...counts].sort((left, right) => right[1] - left[1])) {
    console.log(`  ${String(entry[1]).padStart(3)}  ${entry[0]}`);
  }
  console.log("");
}
for (const layer of layers) {
  const own = verdicts.filter((verdict) => verdict.testCase.layer === layer.name);
  if (own.length === 0) continue;
  const passing = own.filter((verdict) => verdict.status === "pass").length;
  const broken = own.filter((verdict) => verdict.status === "broken").length;
  const note = broken > 0 ? ` (${broken} broken on Node)` : "";
  console.log(`${layer.name}: ${passing}/${own.length} pass, ${percent(passing, own.length)}${note}`);
}

const baseline = readBaseline();
if (values["update-baseline"]) {
  for (const verdict of verdicts) baseline.set(verdict.testCase.name, verdict.status === "pass" ? "pass" : "fail");
  writeBaseline(baseline);
  console.log(`baseline written: ${path.relative(root, baselinePath)}`);
}

const regressions = verdicts.filter(
  (verdict) => verdict.status !== "pass" && baseline.get(verdict.testCase.name) === "pass",
);
const improvements = verdicts.filter(
  (verdict) => verdict.status === "pass" && baseline.get(verdict.testCase.name) === "fail",
);
if (!values["update-baseline"]) {
  if (improvements.length > 0)
    console.log(`improved since the baseline: ${improvements.map((v) => v.testCase.name).join(", ")}`);
  if (regressions.length > 0)
    console.log(`REGRESSED since the baseline: ${regressions.map((v) => v.testCase.name).join(", ")}`);
  const unknown = verdicts.filter((verdict) => !baseline.has(verdict.testCase.name));
  if (unknown.length > 0) console.log(`not in the baseline: ${unknown.map((v) => v.testCase.name).join(", ")}`);
}
process.exit(values.expect && !values["update-baseline"] && regressions.length > 0 ? 1 : 0);
