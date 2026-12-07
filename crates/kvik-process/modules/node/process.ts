/**
 * The code of `node:process` and of the global `process`: an `EventEmitter` with the facts of the process, its
 * environment, its arguments, its exit, its standard streams, and its warnings. Its declaration is
 * `types/node-process.d.ts`. `version` is the version of Node that kvik follows, and `versions.kvik` the one of kvik.
 */

import { nextTick as queueTick } from "kvik:internal/native";
import { coded, invalidArgType, invalidArgValue, outOfRange } from "kvik:internal/node/errors";
import { validateInteger } from "kvik:internal/node/validators";
import * as native from "kvik:internal/process/native";
import { Buffer } from "node:buffer";
import { EventEmitter } from "node:events";
import type { NodeProcess } from "node:process";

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
      } else if (ArrayBuffer.isView(chunk)) {
        bytes = new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength);
      } else if (chunk === null) {
        throw coded(TypeError, "ERR_STREAM_NULL_VALUES", "May not write null values to stream");
      } else {
        throw invalidArgType("chunk", "of type string or an instance of Buffer, TypedArray, or DataView", chunk);
      }
      try {
        native.processWrite(bytes, fd === 2);
      } catch (error) {
        queueTick(() => {
          if (typeof done === "function") (done as (error: unknown) => void)(error);
          stream.emit("error", error);
        });
        return false;
      }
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

Object.defineProperty(process, "exitCode", {
  enumerable: true,
  configurable: false,
  get: () => exitCode,
  set(value: unknown) {
    exitCode = codeOf(value);
    native.processSetExitCode(exitCode ?? 0);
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

native.processSetFaultHook((error, origin, promise) => {
  if (promise === undefined) return uncaught(error, origin);
  if (process.listenerCount("unhandledRejection") === 0) return uncaught(rejectionError(error), origin);
  try {
    process.emit("unhandledRejection", error, promise);
  } catch (thrown) {
    uncaught(thrown, "uncaughtException");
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
  memoryUsage,
  nextTick,
  pid,
  platform,
  ppid,
  release,
  stderr,
  stdin,
  stdout,
  title,
  umask,
  uptime,
  version,
  versions,
} = process as unknown as NodeProcess;

export default process as unknown as NodeProcess;
