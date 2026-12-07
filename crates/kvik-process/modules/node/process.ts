/**
 * The code of `node:process` and of the global `process`: an `EventEmitter` with the facts of the process, its
 * environment, its arguments, its exit, its standard streams, and its warnings. Its declaration is
 * `types/node-process.d.ts`. `version` is the version of Node that kvik follows, and `versions.kvik` the one of kvik.
 */

import { nextTick as queueTick } from "kvik:internal/native";
import { coded, invalidArgType, outOfRange } from "kvik:internal/node/errors";
import * as native from "kvik:internal/process/native";
import { Buffer } from "node:buffer";
import { EventEmitter } from "node:events";
import type { NodeProcess } from "node:process";

/** The version of Node that kvik follows. */
const NODE_VERSION = "26.10.0";

const facts = native.processFacts();

/** The class of `process`, which Node names `process`. */
const ProcessClass = function process() {} as unknown as { prototype: object };
Object.setPrototypeOf(ProcessClass.prototype, EventEmitter.prototype);

/** The process, as Node gives it. */
const process = Object.create(ProcessClass.prototype) as EventEmitter & Record<string, unknown>;
EventEmitter.init.call(process);

/** The exit code that the program set, or `undefined`. */
let exitCode: number | undefined;
/** `exit` was emitted: a second exit does not emit it again. */
let exiting = false;

/**
 * `value` as an exit code, as Node checks it: an integer, a text of an integer, `null`, or `undefined`.
 *
 * @param value The value.
 * @returns The code, or `undefined` for `null` and `undefined`.
 */
function codeOf(value: unknown): number | undefined {
  if (value === undefined || value === null) return undefined;
  const code = typeof value === "string" && value !== "" && Number.isInteger(+value) ? +value : value;
  if (typeof code !== "number") throw invalidArgType("code", "of type number", value);
  if (!Number.isInteger(code)) throw outOfRange("code", "an integer", code);
  return code;
}

/** The environment: a copy of the variables of the process, whose values are strings, as in Node. */
function environment(): Record<string, string> {
  const variables: Record<string, string> = Object.create(null);
  const pairs = native.processEnvironment();
  for (let index = 0; index + 1 < pairs.length; index += 2)
    variables[pairs[index] as string] = pairs[index + 1] as string;
  return new Proxy(variables, {
    set(target, name, value) {
      return Reflect.set(target, name, String(value));
    },
    defineProperty(target, name, descriptor) {
      return Reflect.defineProperty(target, name, { ...descriptor, value: String(descriptor.value) });
    },
  });
}

/** A standard output stream, as `process.stdout` and `process.stderr` give it. */
function outputStream(fd: 1 | 2): EventEmitter & Record<string, unknown> {
  const stream = new EventEmitter() as EventEmitter & Record<string, unknown>;
  const terminal = native.processTerminal(fd);
  Object.assign(stream, {
    fd,
    writable: true,
    write(chunk: unknown, encoding?: unknown, callback?: unknown): boolean {
      const done = typeof encoding === "function" ? encoding : callback;
      let bytes: Uint8Array;
      if (typeof chunk === "string") {
        bytes = typeof encoding === "string" ? Buffer.from(chunk, encoding as "utf8") : new TextEncoder().encode(chunk);
      } else if (chunk instanceof Uint8Array) {
        bytes = chunk;
      } else {
        throw invalidArgType("chunk", "of type string or an instance of Buffer or Uint8Array", chunk);
      }
      native.processWrite(bytes, fd === 2);
      if (typeof done === "function") queueTick(done as () => void);
      return true;
    },
    end(chunk?: unknown, encoding?: unknown, callback?: unknown): unknown {
      if (chunk !== undefined && chunk !== null && typeof chunk !== "function") {
        (stream.write as (chunk: unknown, encoding?: unknown) => boolean)(chunk, encoding);
      }
      const done = [chunk, encoding, callback].find((value) => typeof value === "function");
      if (done !== undefined) queueTick(done as () => void);
      return stream;
    },
  });
  if (terminal !== undefined) Object.assign(stream, { isTTY: true, columns: terminal.columns, rows: terminal.rows });
  return stream;
}

/** The standard input: its descriptor, and `isTTY` on a terminal. Reads come with `node:stream`. */
function inputStream(): EventEmitter & Record<string, unknown> {
  const stream = new EventEmitter() as EventEmitter & Record<string, unknown>;
  stream.fd = 0;
  if (native.processTerminal(0) !== undefined) stream.isTTY = true;
  return stream;
}

/** Whether the hint of `--trace-warnings` was written. */
let hinted = false;

/** Write `warning` to the standard error, as Node does: `(kvik:pid) [code] Name: message`. */
function printWarning(warning: Error & { code?: string }): void {
  const code = warning.code === undefined ? "" : `[${warning.code}] `;
  let text = `(kvik:${facts.pid}) ${code}${warning.name}: ${warning.message}\n`;
  if (!hinted) {
    hinted = true;
    text += "(Use `kvik --trace-warnings ...` to show where the warning was created)\n";
  }
  native.processWrite(new TextEncoder().encode(text), true);
}

/**
 * Emit `warning` on the next tick, as `process.emitWarning` of Node does: a text with the type `type`, or an error.
 *
 * @param warning The text or the error.
 * @param type The type, or the options `{ type, code, detail }`.
 * @param code The code of the warning.
 */
function warn(warning: unknown, type?: unknown, code?: unknown): void {
  let name = "Warning";
  let detail: unknown;
  if (typeof type === "object" && type !== null) {
    const options = type as { type?: unknown; code?: unknown; detail?: unknown };
    name = typeof options.type === "string" ? options.type : name;
    code = options.code;
    detail = options.detail;
  } else if (typeof type === "string") {
    name = type;
  }
  let error: Error & { code?: unknown; detail?: unknown };
  if (typeof warning === "string") {
    error = new Error(warning);
    error.name = name;
    if (code !== undefined) error.code = code;
    if (typeof detail === "string") error.detail = detail;
  } else if (warning instanceof Error) {
    error = warning;
  } else {
    throw invalidArgType("warning", "of type string or an instance of Error", warning);
  }
  queueTick(() => process.emit("warning", error));
}

process.on("warning", printWarning);

Object.assign(process, {
  title: "kvik",
  version: `v${NODE_VERSION}`,
  versions: { node: NODE_VERSION, kvik: facts.version },
  release: { name: "node" },
  platform: facts.platform,
  arch: facts.arch,
  pid: facts.pid,
  ppid: facts.ppid,
  execPath: facts.execPath,
  argv0: facts.argv0,
  argv: native.processArgv(),
  execArgv: [],
  env: environment(),
  stdin: inputStream(),
  stdout: outputStream(1),
  stderr: outputStream(2),
  cwd: () => native.processCwd(),
  chdir(directory: unknown): void {
    if (typeof directory !== "string") throw invalidArgType("directory", "of type string", directory);
    native.processChdir(directory);
  },
  getuid: () => facts.uid,
  getgid: () => facts.gid,
  geteuid: () => facts.euid,
  getegid: () => facts.egid,
  nextTick(callback: unknown, ...args: unknown[]): void {
    if (typeof callback !== "function") throw invalidArgType("callback", "of type function", callback);
    queueTick(callback as (...args: unknown[]) => void, ...args);
  },
  emitWarning: warn,
  hrtime: Object.assign(
    (previous?: readonly [number, number]): [number, number] => {
      const [seconds, nanoseconds] = native.processHrtime();
      if (previous === undefined) return [seconds, nanoseconds];
      const difference = (seconds - previous[0]) * 1e9 + nanoseconds - previous[1];
      return [Math.floor(difference / 1e9), difference % 1e9];
    },
    {
      bigint: (): bigint => {
        const [seconds, nanoseconds] = native.processHrtime();
        return BigInt(seconds) * 1_000_000_000n + BigInt(nanoseconds);
      },
    },
  ),
  uptime: (): number => {
    const [seconds, nanoseconds] = native.processHrtime();
    return seconds + nanoseconds / 1e9;
  },
  kill(pid: unknown, signal: unknown = "SIGTERM"): true {
    if (typeof pid !== "number" || !Number.isInteger(pid)) throw invalidArgType("pid", "of type number", pid);
    let number: number | undefined;
    if (typeof signal === "number") number = signal;
    else if (typeof signal === "string") number = native.processSignal(signal);
    if (number === undefined) throw coded(TypeError, "ERR_UNKNOWN_SIGNAL", `Unknown signal: ${String(signal)}`);
    const failure = native.processKillPid(pid, number);
    if (failure !== undefined) {
      throw Object.assign(new Error(`kill ${failure.code}`), {
        errno: failure.errno,
        code: failure.code,
        syscall: "kill",
      });
    }
    return true;
  },
  exit(code?: unknown): never {
    const checked = codeOf(code);
    if (checked !== undefined) exitCode = checked;
    if (!exiting) {
      exiting = true;
      native.processSetExitCode(exitCode ?? 0);
      process.emit("exit", exitCode ?? 0);
    }
    native.processExit(exitCode ?? 0);
    throw new Error("the host did not end the process");
  },
});

Object.defineProperty(process, "exitCode", {
  enumerable: true,
  configurable: false,
  get: () => exitCode,
  set(value: unknown) {
    exitCode = codeOf(value);
    native.processSetExitCode(exitCode ?? 0);
  },
});

native.processSetExitHook((event) => {
  if (event === "beforeExit") {
    process.emit("beforeExit", exitCode ?? 0);
  } else if (!exiting) {
    exiting = true;
    process.emit("exit", exitCode ?? 0);
  }
});

export const {
  argv,
  argv0,
  arch,
  chdir,
  cwd,
  emitWarning,
  env,
  execArgv,
  execPath,
  exit,
  getegid,
  geteuid,
  getgid,
  getuid,
  hrtime,
  kill,
  nextTick,
  pid,
  platform,
  ppid,
  release,
  stderr,
  stdin,
  stdout,
  title,
  uptime,
  version,
  versions,
} = process as unknown as NodeProcess;

export default process as unknown as NodeProcess;
