/**
 * `kvik test`, as `node --test` runs files (`lib/internal/test_runner/runner.js` of Node 26): it finds the test files,
 * runs each one in its own `kvik run` with `NODE_TEST_CONTEXT=child`, and prints their events in the order of the
 * files with the `spec` reporter, then the summary of the whole run.
 */

import { count, counters, EVENT_MARK, SpecReporter, type TestData, type TestEvent } from "kvik:internal/test/report";
import { spawn } from "node:child_process";
import { type Dirent, lstatSync, readdirSync, statSync } from "node:fs";
import { availableParallelism } from "node:os";
import { isAbsolute, join, relative, resolve } from "node:path";

/** The settings of a run, from the command line. */
interface Settings {
  readonly patterns: string[];
  readonly namePatterns: string[];
  readonly skipPatterns: string[];
  only: boolean;
  concurrency: number;
  timeout?: number;
}

/** The default pattern of `node --test`, with the TypeScript extensions that Node 26 strips. */
const DEFAULT_PATTERN = "**/{test,test/**/*,test-*,*[._-]test}.{js,mjs,cjs,ts,mts,cts}";

/** The flags of `node --test` that take a value. */
const VALUE_FLAGS = [
  "--test-name-pattern",
  "--test-skip-pattern",
  "--test-concurrency",
  "--test-timeout",
  "--test-reporter",
];

/** The settings of `args`, the arguments after `kvik test`. A bad argument throws the text of the fault. */
function settingsOf(args: readonly string[]): Settings {
  const settings: Settings = {
    patterns: [],
    namePatterns: [],
    skipPatterns: [],
    only: false,
    concurrency: Math.max(availableParallelism() - 1, 1),
  };
  for (let index = 0; index < args.length; index++) {
    const argument = args[index] as string;
    if (argument === "--") {
      settings.patterns.push(...args.slice(index + 1));
      break;
    }
    if (!argument.startsWith("-")) {
      settings.patterns.push(argument);
      continue;
    }
    if (argument === "--test-only") {
      settings.only = true;
      continue;
    }
    const equals = argument.indexOf("=");
    const flag = equals === -1 ? argument : argument.slice(0, equals);
    if (!VALUE_FLAGS.includes(flag)) throw `test has no option ${argument}`;
    const value = equals === -1 ? args[++index] : argument.slice(equals + 1);
    if (value === undefined || value === "") throw `${flag} needs a value`;
    applyFlag(settings, flag, value);
  }
  return settings;
}

/** Apply the flag `flag` with `value` to `settings`. */
function applyFlag(settings: Settings, flag: string, value: string): void {
  switch (flag) {
    case "--test-name-pattern":
      settings.namePatterns.push(value);
      break;
    case "--test-skip-pattern":
      settings.skipPatterns.push(value);
      break;
    case "--test-concurrency":
      if (!/^[1-9]\d*$/.test(value)) throw `--test-concurrency needs a positive integer, not ${value}`;
      settings.concurrency = Number(value);
      break;
    case "--test-timeout":
      if (!/^\d+$/.test(value)) throw `--test-timeout needs milliseconds, not ${value}`;
      settings.timeout = Number(value);
      break;
    case "--test-reporter":
      if (value !== "spec") throw `the reporter ${value} does not exist: kvik test has spec only`;
      break;
  }
}

/** Whether `pattern` holds a character of a glob. */
const hasMagic = (pattern: string): boolean => /[*?[\]{}]/.test(pattern);

/** The regular expression of a glob over paths with `/`: `**`, `*`, `?`, `[...]`, and `{a,b}`. */
function globPattern(glob: string): RegExp {
  let source = "";
  let braces = 0;
  for (let index = 0; index < glob.length; index++) {
    const character = glob[index] as string;
    if (glob.startsWith("**/", index)) {
      source += "(?:.*/)?";
      index += 2;
    } else if (glob.startsWith("**", index)) {
      source += ".*";
      index += 1;
    } else if (character === "*") source += "[^/]*";
    else if (character === "?") source += "[^/]";
    else if (character === "{") {
      braces++;
      source += "(?:";
    } else if (character === "}" && braces > 0) {
      braces--;
      source += ")";
    } else if (character === "," && braces > 0) source += "|";
    else if (character === "[") {
      const end = glob.indexOf("]", index + 1);
      source += end === -1 ? "\\[" : `[${glob.slice(index + 1, end).replace(/\\/g, "\\\\")}]`;
      if (end !== -1) index = end;
    } else source += character.replace(/[.+^$()|\\]/g, "\\$&");
  }
  return new RegExp(`^${source}$`);
}

/**
 * Each file below `folder`, as a path relative to `base`, without `node_modules` and hidden folders. A link to a file,
 * or a link that leads nowhere, counts as a file, as the glob of Node counts it.
 */
function filesBelow(folder: string, base: string, found: string[] = []): string[] {
  let entries: Dirent[];
  try {
    entries = readdirSync(folder, { withFileTypes: true });
  } catch {
    return found;
  }
  for (const entry of entries) {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) {
      if (entry.name !== "node_modules" && !entry.name.startsWith(".")) filesBelow(path, base, found);
    } else if (
      entry.isFile() ||
      (entry.isSymbolicLink() && statSync(path, { throwIfNoEntry: false })?.isDirectory() !== true)
    ) {
      found.push(relative(base, path));
    }
  }
  return found;
}

/** The files of the glob `glob`, relative to `cwd` unless the glob is absolute. A hidden file needs a glob that names it. */
function globFiles(glob: string, cwd: string): string[] {
  const absolute = isAbsolute(glob);
  const base = absolute ? "/" : cwd;
  const relativeGlob = absolute ? glob.slice(1) : glob.replace(/^\.\//, "");
  const pattern = globPattern(relativeGlob);
  const hiddenNamed = (relativeGlob.split("/").at(-1) as string).startsWith(".");
  const prefix: string[] = [];
  for (const part of relativeGlob.split("/").slice(0, -1)) {
    if (hasMagic(part)) break;
    prefix.push(part);
  }
  return filesBelow(resolve(base, ...prefix), base)
    .filter((file) => pattern.test(file) && (hiddenNamed || !(file.split("/").at(-1) as string).startsWith(".")))
    .map((file) => (absolute ? `/${file}` : file));
}

/**
 * The test files of `patterns`, as `createTestFileList` of Node finds them: no pattern searches the default pattern, a
 * folder searches it inside the folder, and a name without a glob is that file, which must exist.
 */
function testFiles(patterns: readonly string[], cwd: string): string[] {
  const found = new Set<string>();
  for (const pattern of patterns.length === 0 ? [DEFAULT_PATTERN] : patterns) {
    if (hasMagic(pattern)) {
      for (const file of globFiles(pattern, cwd)) found.add(file);
      continue;
    }
    const path = resolve(cwd, pattern);
    if (statSync(path, { throwIfNoEntry: false })?.isDirectory() === true) {
      for (const file of globFiles(`${pattern.replace(/[\\/]+$/, "")}/${DEFAULT_PATTERN}`, cwd)) found.add(file);
    } else if (lstatSync(path, { throwIfNoEntry: false }) !== undefined) found.add(pattern);
    else throw `Could not find '${pattern}'`;
  }
  return [...found].sort();
}

/** How the run of a file ended, beside the events that it gave. */
interface FileEnd {
  readonly topLevel: boolean;
  readonly failed: boolean;
  readonly code: number | null;
  readonly duration: number;
}

/** Split the stdout of a child into its own output and its events, and give each one to `emit` in order. */
function eventReader(emit: (event: TestEvent) => void): { read: (text: string) => void; end: () => void } {
  let buffer = "";
  const output = (message: string): void => {
    if (message !== "") emit({ type: "test:stdout", data: { message } });
  };
  return {
    read(text: string) {
      buffer += text;
      for (;;) {
        const mark = buffer.indexOf(EVENT_MARK);
        if (mark === -1) {
          const start = buffer.lastIndexOf(EVENT_MARK[0] as string);
          const keep = start !== -1 && EVENT_MARK.startsWith(buffer.slice(start)) ? start : buffer.length;
          output(buffer.slice(0, keep));
          buffer = buffer.slice(keep);
          return;
        }
        const end = buffer.indexOf("\n", mark);
        output(buffer.slice(0, mark));
        buffer = buffer.slice(mark);
        if (end === -1) return;
        emit(JSON.parse(buffer.slice(EVENT_MARK.length, end - mark)) as TestEvent);
        buffer = buffer.slice(end - mark + 1);
      }
    },
    end() {
      output(buffer);
      buffer = "";
    },
  };
}

/** Run the test file `file` in a child, give each of its events to `emit` in order, and give how it ended. */
function runFile(file: string, settings: Settings, emit: (event: TestEvent) => void): Promise<FileEnd> {
  const started = process.hrtime.bigint();
  const options = { namePatterns: settings.namePatterns, skipPatterns: settings.skipPatterns, only: settings.only };
  const child = spawn(process.execPath, ["run", file], {
    stdio: ["ignore", "pipe", "pipe"],
    env: {
      ...process.env,
      NODE_TEST_CONTEXT: "child",
      KVIK_TEST_OPTIONS: JSON.stringify(
        settings.timeout === undefined ? options : { ...options, timeout: settings.timeout },
      ),
    },
  });
  let topLevel = false;
  let failed = false;
  const reader = eventReader((event) => {
    if (event.type === "test:pass" || event.type === "test:fail") {
      if (event.data.nesting === 0) topLevel = true;
      if (event.type === "test:fail") failed = true;
    }
    emit(event);
  });
  const stdout = child.stdout as NodeJS.ReadableStream & { setEncoding: (encoding: string) => void };
  const stderr = child.stderr as NodeJS.ReadableStream & { setEncoding: (encoding: string) => void };
  stdout.setEncoding("utf8");
  stdout.on("data", (text: string) => reader.read(text));
  stderr.setEncoding("utf8");
  stderr.on("data", (message: string) => emit({ type: "test:stderr", data: { message } }));
  return new Promise((done) => {
    child.on("close", (code: number | null) => {
      reader.end();
      done({ topLevel, failed, code, duration: Number(process.hrtime.bigint() - started) / 1_000_000 });
    });
  });
}

/** The test of a file that reported no test, or that failed outside of its tests: its path and its exit code. */
function fileTest(file: string, run: FileEnd, cwd: string): TestEvent {
  const passed = run.code === 0;
  const data: TestData = {
    name: relative(cwd, resolve(cwd, file)),
    nesting: 0,
    file: resolve(cwd, file),
    line: 1,
    column: 1,
    details: {
      duration_ms: run.duration,
      type: "test",
      cancelled: false,
      ...(passed ? {} : { error: { failureType: "testCodeFailure", inspected: "'test failed'" } }),
    },
  };
  return { type: passed ? "test:pass" : "test:fail", data };
}

/**
 * Run each file of `settings`, at most `concurrency` at once, and print their reports in the order of the files: the
 * events of the first file that has not ended go out at once, and those of a later file wait for the files before it.
 */
async function runAll(files: readonly string[], settings: Settings, cwd: string): Promise<boolean> {
  const reporter = new SpecReporter();
  const counts = counters();
  let success = true;
  const write = (event: TestEvent): void => {
    if (event.type === "test:pass" || event.type === "test:fail") {
      if (!count(counts, event.data, event.type === "test:pass")) success = false;
    }
    process.stdout.write(reporter.event(event));
  };
  const waiting: TestEvent[][] = files.map(() => []);
  const ended: boolean[] = files.map(() => false);
  let printing = 0;
  const flush = (): void => {
    while (printing < files.length) {
      for (const event of (waiting[printing] as TestEvent[]).splice(0)) write(event);
      if (!ended[printing]) return;
      printing++;
    }
  };
  let next = 0;
  const worker = async (): Promise<void> => {
    while (next < files.length) {
      const index = next++;
      const file = files[index] as string;
      const queue = waiting[index] as TestEvent[];
      const end = await runFile(file, settings, (event) => {
        if (index === printing) write(event);
        else queue.push(event);
      });
      if (!end.topLevel || (end.code !== 0 && !end.failed)) queue.push(fileTest(file, end, cwd));
      ended[index] = true;
      flush();
    }
  };
  const started = process.hrtime.bigint();
  await Promise.all(Array.from({ length: Math.min(settings.concurrency, files.length) }, worker));
  process.stdout.write(reporter.summary(counts, Number(process.hrtime.bigint() - started) / 1_000_000));
  return success;
}

const cwd = process.cwd();
try {
  const settings = settingsOf(process.argv.slice(2));
  const files = testFiles(settings.patterns, cwd);
  if (!(await runAll(files, settings, cwd))) process.exitCode = 1;
} catch (fault) {
  if (typeof fault !== "string") throw fault;
  const missing = fault.startsWith("Could not find");
  process.stderr.write(missing ? `${fault}\n` : `kvik: ${fault}\n`);
  process.exitCode = missing ? 1 : 2;
}
