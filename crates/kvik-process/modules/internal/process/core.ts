/**
 * The implementation of the global `process` and `node:process`: an `EventEmitter` with the facts of the process, its
 * environment, its arguments, its exit, its lazy standard streams on `node:stream`, and its warnings.
 */

import { importSync, nextTick as queueTick } from "kvik:internal/native";
import { coded, invalidArgType, invalidArgValue, outOfRange } from "kvik:internal/node/errors";
import { validateInteger } from "kvik:internal/node/validators";
import * as native from "kvik:internal/process/native";
import { stdinReader } from "kvik:internal/process/stdin";
import { EventEmitter } from "node:events";
import type { Readable, Writable } from "node:stream";
import type * as Tty from "node:tty";

export interface OutputStream extends Writable {
  readonly fd: 1 | 2;
  readonly isTTY?: true;
  readonly columns?: number;
  readonly rows?: number;
}

export interface InputStream extends Readable {
  readonly fd: 0;
  readonly isTTY?: true;
}

export interface NodeProcess extends EventEmitter {
  title: string;
  readonly version: string;
  readonly versions: { readonly node: string; readonly kvik: string };
  readonly release: { readonly name: "node" };
  readonly platform: string;
  readonly arch: string;
  readonly pid: number;
  readonly ppid: number;
  readonly execPath: string;
  readonly argv0: string;
  argv: string[];
  readonly execArgv: string[];
  env: Record<string, string | undefined>;
  readonly stdin: InputStream;
  readonly stdout: OutputStream;
  readonly stderr: OutputStream;
  exitCode: number | string | null | undefined;
  cwd: () => string;
  chdir: (directory: string) => void;
  exit: (code?: number | string | null) => never;
  nextTick: (callback: (...args: unknown[]) => void, ...args: unknown[]) => void;
  hrtime: {
    (time?: [number, number]): [number, number];
    bigint: () => bigint;
  };
  uptime: () => number;
  memoryUsage: {
    (): { rss: number; heapTotal: number; heapUsed: number; external: number; arrayBuffers: number };
    rss: () => number;
  };
  umask: (mask?: number | string) => number;
  kill: (pid: number, signal?: string | number) => true;
  getuid: () => number;
  geteuid: () => number;
  getgid: () => number;
  getegid: () => number;
  emitWarning: (warning: string | Error, ...args: unknown[]) => void;
}

/** The version of Node that kvik follows. */
const NODE_VERSION = "26.10.0";

const facts = native.processFacts();

/** The `setImmediate` of kvik, which a program that replaces the global does not change. */
const queueImmediate = setImmediate;

/** The class of `process`, which Node names `process`. */
const ProcessClass = function process() {} as unknown as { prototype: object };
Object.setPrototypeOf(ProcessClass.prototype, EventEmitter.prototype);
Object.defineProperty(ProcessClass.prototype, Symbol.toStringTag, { value: "process", configurable: true });

/** The process, as Node gives it. */
const process = Object.create(ProcessClass.prototype) as EventEmitter & Record<string, unknown>;
EventEmitter.init.call(process);

/** The exit code that the program set, or `undefined`. */
let exitCode: number | undefined;
/** `exit` was emitted: a second exit does not emit it again. */
let exiting = false;

/** Lazily loaded `node:stream` namespace so scripts that never touch stdio skip loading `node:stream`. */
let streamModule: typeof import("node:stream") | undefined;

/** Load `node:stream` synchronously on first access and cache the namespace. */
function streams(): typeof import("node:stream") {
  streamModule ??= importSync<typeof import("node:stream")>("node:stream");
  return streamModule;
}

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

/** A property of the environment: a string value that a script can change and delete. */
function variable(value: unknown): PropertyDescriptor {
  return { value: String(value), writable: true, enumerable: true, configurable: true };
}

/** The environment: a copy of the variables of the process, whose values are strings, as in Node. */
function environment(): Record<string, string> {
  const variables: Record<string, string> = {};
  const pairs = native.processEnvironment();
  for (let index = 0; index + 1 < pairs.length; index += 2) {
    Object.defineProperty(variables, pairs[index] as string, variable(pairs[index + 1]));
  }
  return new Proxy(variables, {
    set(target, name, value) {
      if (typeof name === "symbol") throw new TypeError("Cannot convert a Symbol value to a string");
      return Reflect.defineProperty(target, name, variable(value));
    },
    defineProperty(target, name, descriptor) {
      return Reflect.defineProperty(target, name, variable(descriptor.value));
    },
  });
}

/**
 * A standard output stream: a `tty.WriteStream` on a terminal, whose size follows `SIGWINCH`, else a `Writable`. Its
 * writes stay synchronous and flushed, and `_isStdio` keeps `pipe` from ending it.
 */
function outputStream(fd: 1 | 2): NodeProcess["stdout"] | NodeProcess["stderr"] {
  let stream: Writable & { fd: 1 | 2; _isStdio: boolean; _refreshSize?: () => void };
  if (native.processTerminal(fd) !== undefined) {
    const { WriteStream } = importSync<typeof Tty>("node:tty");
    stream = new WriteStream(fd) as unknown as typeof stream;
    Object.assign(stream, { fd, _type: "tty" });
    process.on("SIGWINCH", () => stream._refreshSize?.());
  } else {
    const { Writable: WritableStream } = streams();
    stream = new WritableStream({
      write(chunk, _encoding, callback) {
        try {
          native.processWrite(chunk as Uint8Array, fd);
        } catch (error) {
          callback(error as Error);
          return;
        }
        callback();
      },
    }) as typeof stream;
    stream.fd = fd;
  }
  stream._isStdio = true;
  return stream as unknown as NodeProcess["stdout"];
}

/** The standard input: a `tty.ReadStream` on a terminal, else a `Readable` of the reads of fd 0. */
function inputStream(): NodeProcess["stdin"] {
  if (native.processTerminal(0) !== undefined) {
    const { ReadStream } = importSync<typeof Tty>("node:tty");
    return Object.assign(new ReadStream(0), { fd: 0 }) as unknown as NodeProcess["stdin"];
  }
  const { Readable: ReadableStream } = streams();
  const reader = stdinReader();
  const stream = new ReadableStream(reader.options) as Readable & { fd: 0 };
  reader.attach(stream);
  stream.fd = 0;
  return stream as unknown as NodeProcess["stdin"];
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
  native.processWrite(new TextEncoder().encode(text), 2);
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
  execArgv: native.processExecArgv(),
  env: environment(),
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
      if (!Array.isArray(previous)) throw invalidArgType("time", "an instance of Array", previous);
      if (previous.length !== 2) throw outOfRange("time", "2", previous.length);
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
  memoryUsage: Object.assign(() => ({ ...native.processMemory(), external: 0, arrayBuffers: 0 }), {
    rss: () => native.processResident() ?? native.processMemory().rss,
  }),
  umask(mask?: unknown): number {
    if (mask === undefined) return native.processUmask(undefined);
    if (typeof mask === "string") {
      if (!/^[0-7]+$/.test(mask)) {
        throw invalidArgValue("mask", mask, "must be a 32-bit unsigned integer or an octal string");
      }
      return native.processUmask(Number.parseInt(mask, 8));
    }
    validateInteger(mask, "mask", 0, 4_294_967_295);
    return native.processUmask(mask);
  },
  kill(pid: unknown, signal: unknown = "SIGTERM"): true {
    // biome-ignore lint/suspicious/noDoubleEquals: Node takes a text of a number as a pid with this loose check.
    if (pid != ((pid as number) | 0)) throw invalidArgType("pid", "of type number", pid);
    let number: number | undefined;
    if (typeof signal === "number") number = signal;
    else if (typeof signal === "string") number = native.processSignal(signal);
    if (number === undefined) throw coded(TypeError, "ERR_UNKNOWN_SIGNAL", `Unknown signal: ${String(signal)}`);
    const failure = native.processKillPid(Number(pid), number);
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

let stdinStream: NodeProcess["stdin"] | undefined;
let stdoutStream: NodeProcess["stdout"] | undefined;
let stderrStream: NodeProcess["stderr"] | undefined;

Object.defineProperties(process, {
  stdin: {
    enumerable: true,
    configurable: true,
    get: function getStdin() {
      stdinStream ??= inputStream();
      return stdinStream;
    },
  },
  stdout: {
    enumerable: true,
    configurable: true,
    get: function getStdout() {
      stdoutStream ??= outputStream(1);
      return stdoutStream;
    },
  },
  stderr: {
    enumerable: true,
    configurable: true,
    get: function getStderr() {
      stderrStream ??= outputStream(2);
      return stderrStream;
    },
  },
  exitCode: {
    enumerable: true,
    configurable: false,
    get: () => exitCode,
    set(value: unknown) {
      exitCode = codeOf(value);
      native.processSetExitCode(exitCode ?? 0);
    },
  },
});

native.processSetSignalHook((name, number) => {
  if (process.listenerCount(name) === 0) return;
  process.emit(name, name, number);
});

process.on("removeListener", function unwatchSignal(name: unknown) {
  if (typeof name === "string" && name.startsWith("SIG") && process.listenerCount(name) === 0) {
    native.processUnwatchSignal(name);
  }
});

process.on("newListener", function watchSignal(name: unknown) {
  if (typeof name !== "string" || !name.startsWith("SIG") || process.listenerCount(name) > 0) return;
  const failure = native.processWatchSignal(name);
  if (failure !== undefined) {
    throw Object.assign(new Error(`uv_signal_start ${failure.code}`), {
      errno: failure.errno,
      code: failure.code,
      syscall: "uv_signal_start",
    });
  }
});

/** Make `code` the exit code, as an end that the program did not choose does. */
function setExitCode(code: number): void {
  exitCode = code;
  native.processSetExitCode(code);
}

native.processSetExitHook((event, code) => {
  if (code !== undefined && (exitCode ?? 0) === 0) setExitCode(code);
  if (event === "beforeExit") {
    process.emit("beforeExit", exitCode ?? 0);
  } else if (!exiting) {
    exiting = true;
    process.emit("exit", exitCode ?? 0);
  }
});

/** The value of the data property `key` of `object` or of its prototypes, read without a call of a getter. */
function dataProperty(object: object, key: PropertyKey): unknown {
  for (let current: object | null = object; current !== null; current = Object.getPrototypeOf(current)) {
    const descriptor = Object.getOwnPropertyDescriptor(current, key);
    if (descriptor !== undefined) return descriptor.value;
  }
  return undefined;
}

/** The built-in `Symbol.toStringTag` getter of `%TypedArray%.prototype`, which reads only the internal brand. */
const typedArrayTag = Object.getOwnPropertyDescriptor(
  Object.getPrototypeOf(Uint8Array.prototype),
  Symbol.toStringTag,
)?.get;

/** Built-in slot readers that throw `TypeError` when `this` lacks the brand, invoking no user code. */
const brandChecks: ReadonlyArray<readonly [string, () => unknown]> = [
  ["Date", Date.prototype.getTime],
  ["RegExp", Object.getOwnPropertyDescriptor(RegExp.prototype, "dotAll")?.get ?? RegExp.prototype.toString],
  ["Boolean", Boolean.prototype.valueOf],
  ["Number", Number.prototype.valueOf],
  ["String", String.prototype.valueOf],
  ["Map", Object.getOwnPropertyDescriptor(Map.prototype, "size")?.get ?? (() => {})],
  ["Set", Object.getOwnPropertyDescriptor(Set.prototype, "size")?.get ?? (() => {})],
  ["ArrayBuffer", Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, "byteLength")?.get ?? (() => {})],
  ["DataView", Object.getOwnPropertyDescriptor(DataView.prototype, "byteLength")?.get ?? (() => {})],
];

/** The tag of `value` for `[object Tag]`, read without calling any user getter. */
function objectTag(value: object): string {
  const tag = dataProperty(value, Symbol.toStringTag);
  if (typeof tag === "string") return tag;
  if (Array.isArray(value)) return "Array";
  if (ArrayBuffer.isView(value)) {
    const name = typedArrayTag?.call(value);
    if (typeof name === "string") return name;
  }
  for (const [name, check] of brandChecks) {
    try {
      check.call(value);
      return name;
    } catch {}
  }
  return "Object";
}

/** `text` cut as V8 cuts a long text of a reason: over 128 characters, `head` first and `tail` last ones. */
function cut(text: string, head: number, tail: number): string {
  return text.length > 128 ? `${text.slice(0, head)}...<omitted>...${text.slice(text.length - tail)}` : text;
}

/**
 * `value` as V8 writes a reason, with no call of a getter or a method of the program: the source of a function,
 * `Name: message` of an error, `#<Name>` for an object whose `toString` is the one of `Object`, else its tag.
 */
function describe(value: unknown): string {
  if (typeof value === "function") return cut(Function.prototype.toString.call(value), 111, 2);
  if (typeof value === "symbol") return `Symbol(${cut(value.description ?? "", 56, 56)})`;
  if (typeof value !== "object" || value === null) return String(value);
  const stringify = dataProperty(value, "toString");
  if (stringify === Error.prototype.toString) {
    const name = dataProperty(value, "name");
    const message = dataProperty(value, "message");
    const head = typeof name === "string" ? name : "";
    const text = typeof message === "string" ? message : "";
    return head === "" ? text : text === "" ? head : `${head}: ${text}`;
  }
  const maker = dataProperty(value, "constructor");
  const name = typeof maker === "function" ? dataProperty(maker, "name") : undefined;
  if (stringify === Object.prototype.toString && typeof name === "string" && name !== "") {
    return `#<${name}>`;
  }
  return `[object ${objectTag(value)}]`;
}

/** The error of Node for a rejection whose reason has no stack, such as `Promise.reject(42)`. */
class UnhandledPromiseRejection extends Error {
  code = "ERR_UNHANDLED_REJECTION";
  override name = "UnhandledPromiseRejection";

  constructor(reason: unknown) {
    super(
      "This error originated either by throwing inside of an async function without a catch block, or by rejecting a " +
        `promise which was not handled with .catch(). The promise rejected with the reason "${describe(reason)}".`,
    );
  }
}

/** `reason` as Node gives it to `uncaughtException`: an error, an object with a stack, or an `UnhandledPromiseRejection`. */
function rejectionError(reason: unknown): unknown {
  const errorLike =
    Error.isError(reason) || (typeof reason === "object" && reason !== null && Object.hasOwn(reason, "stack"));
  return errorLike ? reason : new UnhandledPromiseRejection(reason);
}

/**
 * Handle an uncaught exception as Node does: `uncaughtExceptionMonitor`, then `uncaughtException`. Without a listener,
 * the exit code becomes 1 and `exit` is emitted, unless `exit` was emitted already, and the error is thrown for the host
 * to report; a listener that throws makes the code 7, with no `exit`. A handled exception queues an empty immediate, so
 * the loop turns once more and `beforeExit` comes again.
 */
function uncaught(error: unknown, origin: string): void {
  let handled = false;
  try {
    process.emit("uncaughtExceptionMonitor", error, origin);
    handled = process.listenerCount("uncaughtException") > 0;
    if (handled) process.emit("uncaughtException", error, origin);
  } catch (thrown) {
    exiting = true;
    setExitCode(7);
    throw thrown;
  }
  if (handled) {
    queueImmediate(() => {});
    return;
  }
  if (!exiting) {
    exiting = true;
    setExitCode(1);
    try {
      process.emit("exit", 1);
    } catch {}
  }
  throw error;
}

/**
 * Handle a fault that no JavaScript caught, as `process` of Node does: an uncaught exception, or a rejection with no
 * handler. The fault hook of the host loads this module at the first fault and calls it.
 */
export function fault(error: unknown, origin: string, promise: unknown): void {
  if (promise === undefined) {
    uncaught(error, origin);
  } else if (process.listenerCount("unhandledRejection") === 0) {
    uncaught(rejectionError(error), origin);
  } else {
    try {
      process.emit("unhandledRejection", error, promise);
    } catch (thrown) {
      uncaught(thrown, "uncaughtException");
    }
  }
}

export default process as unknown as NodeProcess;
