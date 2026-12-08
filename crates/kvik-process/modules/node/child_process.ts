/**
 * The code of `node:child_process`: `spawn`, `exec`, `execFile`, and their sync forms, as `lib/child_process.js` of
 * Node 26 has them, on the natives of `kvik:internal/process/native`. A child's pipes are streams of `node:stream`.
 * There is no `fork` and no IPC channel.
 */

import { nextTick } from "kvik:internal/native";
import { abortError, coded, invalidArgType, invalidArgValue } from "kvik:internal/node/errors";
import { validateFunction, validateInteger, validateNumber, validateObject } from "kvik:internal/node/validators";
import {
  childClose,
  childEnd,
  childRead,
  childRef,
  childSpawn,
  childSpawnSync,
  childStatus,
  childWrite,
  type ProcessChild,
  type ProcessFailure,
  processKillPid,
} from "kvik:internal/process/native";
import { inspect } from "kvik:internal/web/format";
import { Buffer, type BufferEncoding } from "node:buffer";
import { EventEmitter } from "node:events";

export type StdioOption = "pipe" | "overlapped" | "ignore" | "inherit" | number | null | undefined | { fd: number };

export interface SpawnOptions {
  uid?: number;
  gid?: number;
  windowsHide?: boolean;
  cwd?: string | URL;
  env?: Record<string, string | undefined>;
  argv0?: string;
  stdio?: "pipe" | "overlapped" | "ignore" | "inherit" | StdioOption[];
  detached?: boolean;
  shell?: boolean | string;
  signal?: AbortSignal;
  timeout?: number;
  killSignal?: string | number;
}

export interface SpawnSyncOptions extends SpawnOptions {
  input?: string | ArrayBufferView;
  maxBuffer?: number;
  encoding?: BufferEncoding | "buffer" | null;
}

export interface ExecFileOptions extends SpawnSyncOptions {
  encoding?: BufferEncoding | "buffer" | null;
  maxBuffer?: number;
}

export type ExecOptions = ExecFileOptions;
type ExecCallback = (error: Error | null, stdout: string | Buffer, stderr: string | Buffer) => void;

export interface SpawnSyncReturns<T = Buffer | string> {
  pid: number;
  output: [null, T | null, T | null] | null;
  stdout: T;
  stderr: T;
  status: number | null;
  signal: string | null;
  error?: Error;
}

import { constants } from "node:os";
import { Readable, Writable } from "node:stream";
import { fileURLToPath } from "node:url";

/** The most bytes of the output of `exec` and of the sync forms, as in Node. */
const MAX_BUFFER = 1024 * 1024;

/** The `process` global, read at each use: the environment of a child is `process.env` by default. */
const processGlobal = () =>
  (
    globalThis as unknown as {
      process: {
        env: Record<string, string | undefined>;
        stderr: Writable;
        emitWarning: (message: string, type: string, code: string) => void;
      };
    }
  ).process;

/** Whether the warning DEP0190 of a shell with arguments was emitted: Node emits it once. */
let shellWarned = false;

/** The number of the signal `signal`, a name or a number, as `convertToValidSignal` of Node. */
function signalNumber(signal: unknown): number {
  const signals = constants.signals as Record<string, number>;
  if (typeof signal === "number" && Object.values(signals).includes(signal)) return signal;
  if (typeof signal === "string" && Object.hasOwn(signals, signal)) return signals[signal] as number;
  throw coded(
    TypeError,
    "ERR_UNKNOWN_SIGNAL",
    `Unknown signal: ${typeof signal === "string" ? signal : inspect(signal)}`,
  );
}

/** The error of Node for the `failure` of `syscall`, such as `spawn ls ENOENT`. */
function errnoError(failure: ProcessFailure, syscall: string): Error & Record<string, unknown> {
  const error = new Error(`${syscall} ${failure.code}`) as Error & Record<string, unknown>;
  return Object.assign(error, { errno: failure.errno, code: failure.code, syscall });
}

function checkNoNull(value: unknown, name: string): void {
  if (typeof value === "string" && value.includes("\u0000")) {
    throw invalidArgValue(name, value, "must be a string without null bytes");
  }
}

/** A spawn with its options normalized, as `normalizeSpawnArguments` of Node gives it. */
interface Normalized {
  file: string;
  /** The arguments, `argv0` first. */
  args: string[];
  cwd: string | undefined;
  envPairs: string[];
  detached: boolean;
  options: SpawnOptions & SpawnSyncOptions & { encoding?: BufferEncoding | "buffer" | null };
}

function normalizeSpawnArguments(file: unknown, args: unknown, options: unknown): Normalized {
  if (typeof file !== "string") throw invalidArgType("file", "of type string", file);
  checkNoNull(file, "file");
  if (file.length === 0) throw invalidArgValue("file", file, "cannot be empty");
  let list: string[];
  if (Array.isArray(args)) list = args.slice() as string[];
  else if (args == null) list = [];
  else if (typeof args !== "object") throw invalidArgType("args", "of type object", args);
  else {
    options = args;
    list = [];
  }
  for (const [index, arg] of list.entries()) checkNoNull(arg, `args[${index}]`);
  list = list.map((arg) => `${arg}`);
  if (options !== undefined) validateObject(options, "options");
  const settings = { ...(options as Normalized["options"]) };
  let cwd: string | undefined;
  if (settings.cwd != null) {
    const folder: unknown = settings.cwd;
    if (folder instanceof URL) cwd = fileURLToPath(folder);
    else if (typeof folder === "string") cwd = folder;
    else if (Buffer.isBuffer(folder)) cwd = folder.toString();
    else throw invalidArgType("options.cwd", "of type string or an instance of Buffer or URL", folder);
    checkNoNull(cwd, "options.cwd");
  }
  for (const id of ["uid", "gid"] as const) {
    if (settings[id] != null) validateInteger(settings[id], `options.${id}`, -2_147_483_648, 2_147_483_647);
  }
  if (settings.detached != null && typeof settings.detached !== "boolean") {
    throw invalidArgType("options.detached", "of type boolean", settings.detached);
  }
  if (settings.shell != null && typeof settings.shell !== "boolean" && typeof settings.shell !== "string") {
    throw invalidArgType("options.shell", "of type boolean or string", settings.shell);
  }
  if (settings.argv0 != null) {
    if (typeof settings.argv0 !== "string") throw invalidArgType("options.argv0", "of type string", settings.argv0);
    checkNoNull(settings.argv0, "options.argv0");
  }
  if (settings.shell) {
    checkNoNull(settings.shell, "options.shell");
    if (list.length > 0 && !shellWarned) {
      shellWarned = true;
      processGlobal().emitWarning(
        "Passing args to a child process with shell option true can lead to security vulnerabilities, as the arguments are not escaped, only concatenated.",
        "DeprecationWarning",
        "DEP0190",
      );
    }
    const command = list.length > 0 ? `${file} ${list.join(" ")}` : file;
    file = typeof settings.shell === "string" ? settings.shell : "/bin/sh";
    list = ["-c", command];
  }
  list.unshift(typeof settings.argv0 === "string" ? settings.argv0 : (file as string));
  const env = settings.env || { ...processGlobal().env };
  const envPairs: string[] = [];
  for (const key in env) {
    const value = (env as Record<string, unknown>)[key];
    if (value === undefined) continue;
    checkNoNull(key, `options.env['${key}']`);
    checkNoNull(value, `options.env['${key}']`);
    envPairs.push(key, String(value));
  }
  return { file: file as string, args: list, cwd, envPairs, detached: !!settings.detached, options: settings };
}

/** A stream of `stdio`, as `getValidStdio` of Node reads it: `pipe`, `ignore`, or a descriptor to share. */
type Stdio = "pipe" | "ignore" | number;

function validStdio(stdio: unknown, sync: boolean): Stdio[] {
  let list: unknown[];
  if (stdio === "ignore" || stdio === "pipe" || stdio === "overlapped") list = [stdio, stdio, stdio];
  else if (stdio === "inherit") list = [0, 1, 2];
  else if (Array.isArray(stdio)) list = stdio.slice();
  else throw invalidArgValue("stdio", stdio);
  while (list.length < 3) list.push(undefined);
  return list.slice(0, 3).map((item, index): Stdio => {
    item ??= "pipe";
    if (item === "ignore") return "ignore";
    if (item === "pipe" || item === "overlapped" || (typeof item === "number" && item < 0)) return "pipe";
    if (item === "inherit") return index;
    if (typeof item === "number") return item;
    const fd = (item as { fd?: unknown }).fd;
    if (typeof fd === "number") return fd;
    if (sync && (ArrayBuffer.isView(item) || typeof item === "string")) return "pipe";
    throw invalidArgValue("stdio", item);
  });
}

const stdioNumbers = (stdio: Stdio[]) => stdio.map((item) => (item === "pipe" ? -1 : item === "ignore" ? -2 : item));

/** A readable pipe of a child: each read takes one chunk of the program's output. */
function outputStream(child: ProcessChild, stderr: boolean): Readable {
  return new Readable({
    read(this: Readable) {
      childRead(child, stderr).then(
        (chunk) => this.push(chunk === undefined ? null : Buffer.from(chunk.buffer, chunk.byteOffset, chunk.length)),
        (error: Error) => this.destroy(error),
      );
    },
    destroy(error, callback) {
      childClose(child, stderr);
      callback(error);
    },
  });
}

/** The stdin pipe of a child. */
function inputStream(child: ProcessChild): Writable {
  return new Writable({
    write(chunk: Buffer, _encoding, callback) {
      childWrite(child, chunk).then(() => callback(), callback);
    },
    final(callback) {
      childEnd(child, false);
      callback();
    },
    destroy(error, callback) {
      childEnd(child, true);
      callback(error);
    },
  });
}

/** A child process, as `ChildProcess` of Node: an `EventEmitter` with the pipes of the program. */
export class ChildProcess extends EventEmitter {
  pid: number | undefined = undefined;
  stdin: Writable | null = null;
  stdout: Readable | null = null;
  stderr: Readable | null = null;
  stdio: [Writable | null, Readable | null, Readable | null] = [null, null, null];
  exitCode: number | null = null;
  signalCode: string | null = null;
  killed = false;
  connected = false;
  spawnfile = "";
  spawnargs: string[] = [];
  #native: ProcessChild | undefined;
  #closesNeeded = 1;
  #closesGot = 0;

  /** Start the program of `options`, as `ChildProcess.prototype.spawn` of Node. */
  spawn(options: Normalized & { stdio: Stdio[] }): void {
    this.spawnfile = options.file;
    this.spawnargs = options.args;
    const [argv0, ...args] = options.args;
    const started = childSpawn(
      options.file,
      args,
      argv0 === options.file ? undefined : argv0,
      options.cwd,
      options.envPairs,
      stdioNumbers(options.stdio),
      options.detached,
      options.options.uid,
      options.options.gid,
    );
    if (!("child" in started)) {
      if (!["EACCES", "EAGAIN", "EMFILE", "ENFILE", "ENOENT"].includes(started.code)) {
        throw errnoError(started, "spawn");
      }
      this.#closedStreams(options.stdio);
      nextTick(() => this.#exited(started.errno, null, started));
      return;
    }
    nextTick(() => this.emit("spawn"));
    this.#native = started.child;
    this.pid = started.pid;
    const [stdin, stdout, stderr] = options.stdio;
    if (stdin === "pipe") this.stdin = inputStream(started.child);
    for (const [index, kind] of [stdout, stderr].entries()) {
      if (kind !== "pipe") continue;
      const stream = outputStream(started.child, index === 1);
      this.#closesNeeded++;
      stream.on("close", () => this.#maybeClose());
      stream.read(0);
      if (index === 0) this.stdout = stream;
      else this.stderr = stream;
    }
    this.stdio = [this.stdin, this.stdout, this.stderr];
    childStatus(started.child).then(
      (status) => this.#exited(status.signal === undefined ? status.code : 0, status.signal ?? null),
      (error: Error) => this.emit("error", error),
    );
  }

  /**
   * The streams of a start that failed, as Node makes them: one for each pipe, destroyed, so that a listener that the
   * code adds after `spawn` gets no `TypeError`, and the `error` event of the child comes.
   */
  #closedStreams(stdio: Stdio[]): void {
    const closed = <T extends Readable | Writable>(stream: T): T => stream.destroy() as T;
    if (stdio[0] === "pipe") this.stdin = closed(new Writable());
    if (stdio[1] === "pipe") this.stdout = closed(new Readable());
    if (stdio[2] === "pipe") this.stderr = closed(new Readable());
    this.stdio = [this.stdin, this.stdout, this.stderr];
  }

  /** The end of the program, or the failure of its start with the negative `errno` of Node as its code. */
  #exited(code: number, signal: string | null, failure?: ProcessFailure): void {
    if (signal !== null) this.signalCode = signal;
    else this.exitCode = code;
    this.stdin?.destroy();
    this.#native = undefined;
    if (failure !== undefined) {
      const error = errnoError(failure, `spawn ${this.spawnfile}`);
      error.path = this.spawnfile;
      error.spawnargs = this.spawnargs.slice(1);
      this.emit("error", error);
    } else {
      this.emit("exit", this.exitCode, this.signalCode);
    }
    nextTick(() => {
      for (const stream of [this.stdout, this.stderr]) if (stream?.readable) stream.resume();
    });
    this.#maybeClose();
  }

  #maybeClose(): void {
    if (++this.#closesGot === this.#closesNeeded) this.emit("close", this.exitCode, this.signalCode);
  }

  /** Send `signal` to the program: `true` when it went, `false` after the end of the program. */
  kill(signal: unknown = "SIGTERM"): boolean {
    const number = signal === 0 ? 0 : signalNumber(signal);
    if (this.#native === undefined || this.pid === undefined) return false;
    const failure = processKillPid(this.pid, number);
    if (failure === undefined) {
      this.killed = true;
      return true;
    }
    if (failure.code === "EINVAL" || failure.code === "ENOSYS") throw errnoError(failure, "kill");
    if (failure.code !== "ESRCH") this.emit("error", errnoError(failure, "kill"));
    return false;
  }

  ref(): void {
    if (this.#native !== undefined) childRef(this.#native, true);
  }

  unref(): void {
    if (this.#native !== undefined) childRef(this.#native, false);
  }

  [Symbol.dispose](): void {
    if (!this.killed) this.kill();
  }
}

function validateTimeout(timeout: unknown): void {
  if (timeout != null) validateInteger(timeout, "timeout", 0);
}

function killSignalOf(killSignal: unknown): number | undefined {
  if (typeof killSignal === "string" || typeof killSignal === "number") return signalNumber(killSignal);
  if (killSignal != null) throw invalidArgType("options.killSignal", "of type string or number", killSignal);
  return undefined;
}

/** Start `file` with `args`, as `spawn` of Node. */
export function spawn(file: string, args?: readonly string[] | SpawnOptions, options?: SpawnOptions): ChildProcess;
export function spawn(file: string, args?: unknown, options?: unknown): ChildProcess {
  const normalized = normalizeSpawnArguments(file, args, options);
  const { options: settings } = normalized;
  validateTimeout(settings.timeout);
  const signal = settings.signal;
  if (signal !== undefined && (signal === null || typeof signal !== "object" || !("aborted" in signal))) {
    throw invalidArgType("options.signal", "an instance of AbortSignal", signal);
  }
  const killSignal = killSignalOf(settings.killSignal) ?? signalNumber("SIGTERM");
  const child = new ChildProcess();
  child.spawn({ ...normalized, stdio: validStdio(settings.stdio ?? "pipe", false) });
  if (settings.timeout !== undefined && settings.timeout > 0) {
    let timer: ReturnType<typeof setTimeout> | undefined = setTimeout(() => {
      timer = undefined;
      try {
        child.kill(killSignal);
      } catch (error) {
        child.emit("error", error);
      }
    }, settings.timeout);
    child.once("close", () => clearTimeout(timer));
  }
  if (signal !== undefined) {
    const onAbort = () => {
      try {
        if (child.kill(killSignal)) child.emit("error", abortError(signal));
      } catch (error) {
        child.emit("error", error);
      }
    };
    if (signal.aborted) nextTick(onAbort);
    else {
      signal.addEventListener("abort", onAbort, { once: true });
      child.once("exit", () => signal.removeEventListener("abort", onAbort));
    }
  }
  return child;
}

/** The arguments of `execFile` and `execFileSync`, as `normalizeExecFileArgs` of Node reads them. */
function normalizeExecFileArgs(file: string, args: unknown, options: unknown, callback?: unknown) {
  if (Array.isArray(args)) args = args.slice();
  else if (args != null && typeof args === "object") {
    callback = options;
    options = args;
    args = null;
  } else if (typeof args === "function") {
    callback = args;
    options = null;
    args = null;
  }
  args ??= [];
  if (typeof options === "function") callback = options;
  else if (options != null) validateObject(options, "options");
  options ??= {};
  if (callback != null) validateFunction(callback, "callback");
  const argv0 = (options as { argv0?: unknown }).argv0;
  if (argv0 != null) {
    if (typeof argv0 !== "string") throw invalidArgType("options.argv0", "of type string", argv0);
    checkNoNull(argv0, "options.argv0");
  }
  return {
    file,
    args: args as string[],
    options: options as ExecFileOptions & Record<string, unknown>,
    callback: callback as ((error: Error | null, stdout: unknown, stderr: unknown) => void) | undefined,
  };
}

/** An error of a command that failed, with `code`, `killed`, `signal`, and `cmd`. */
function commandError(message: string, fields: Record<string, unknown>): Error & Record<string, unknown> {
  return Object.assign(new Error(message) as Error & Record<string, unknown>, fields);
}

/** Run `file` with `args`, and give its whole output to `callback`, as `execFile` of Node. */
export function execFile(
  file: string,
  args?: readonly string[] | ExecFileOptions | ExecCallback | null,
  options?: ExecFileOptions | ExecCallback | null,
  callback?: ExecCallback,
): ChildProcess;
export function execFile(file: string, args?: unknown, options?: unknown, callback?: unknown): ChildProcess {
  const normalized = normalizeExecFileArgs(file, args, options, callback);
  const done = normalized.callback;
  const settings = {
    encoding: "utf8" as BufferEncoding | "buffer" | null,
    timeout: 0,
    maxBuffer: MAX_BUFFER,
    killSignal: "SIGTERM" as string | number,
    cwd: null as string | URL | null,
    env: null as Record<string, string | undefined> | null,
    shell: false as boolean | string,
    ...normalized.options,
  };
  validateTimeout(settings.timeout);
  if (settings.maxBuffer != null) validateNumber(settings.maxBuffer, "options.maxBuffer", 0);
  const killSignal = killSignalOf(settings.killSignal);
  const child = spawn(normalized.file, normalized.args, {
    cwd: settings.cwd ?? undefined,
    env: settings.env ?? undefined,
    shell: settings.shell,
    signal: settings.signal,
  });
  const encoding =
    settings.encoding !== "buffer" && settings.encoding && Buffer.isEncoding(settings.encoding)
      ? settings.encoding
      : null;
  const output: [unknown[], unknown[]] = [[], []];
  const lengths = [0, 0];
  let killed = false;
  let exited = false;
  let failure: (Error & Record<string, unknown>) | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const joined = (index: 0 | 1) => (encoding ? output[index].join("") : Buffer.concat(output[index] as Buffer[]));
  const exithandler = (code?: number | null, signal?: string | null) => {
    if (exited) return;
    exited = true;
    clearTimeout(timer);
    if (!done) return;
    const stdout = joined(0);
    const stderr = joined(1);
    if (!failure && code === 0 && signal === null) {
      done(null, stdout, stderr);
      return;
    }
    let cmd = normalized.file;
    if (normalized.args.length > 0) cmd += ` ${normalized.args.join(" ")}`;
    failure ||= commandError(`Command failed: ${cmd}\n${stderr}`, {
      code: code !== undefined && code !== null && code < 0 ? errnoName(code) : code,
      killed: child.killed || killed,
      signal,
    });
    failure.cmd = cmd;
    done(failure, stdout, stderr);
  };
  const kill = () => {
    child.stdout?.destroy();
    child.stderr?.destroy();
    killed = true;
    try {
      child.kill(killSignal);
    } catch (error) {
      failure = error as Error & Record<string, unknown>;
      exithandler();
    }
  };
  if (settings.timeout > 0) {
    timer = setTimeout(() => {
      kill();
      timer = undefined;
    }, settings.timeout);
  }
  for (const [index, stream] of [child.stdout, child.stderr].entries()) {
    if (stream === null) continue;
    if (encoding) stream.setEncoding(encoding);
    stream.on("data", (chunk: string | Buffer) => {
      const list = output[index as 0 | 1];
      if (settings.maxBuffer === Number.POSITIVE_INFINITY) {
        list.push(chunk);
        return;
      }
      const length = typeof chunk === "string" ? Buffer.byteLength(chunk, encoding ?? "utf8") : chunk.length;
      lengths[index] = (lengths[index] as number) + length;
      if ((lengths[index] as number) > settings.maxBuffer) {
        list.push(chunk.slice(0, settings.maxBuffer - ((lengths[index] as number) - length)));
        failure = coded(
          RangeError,
          "ERR_CHILD_PROCESS_STDIO_MAXBUFFER",
          `${index === 0 ? "stdout" : "stderr"} maxBuffer length exceeded`,
        ) as unknown as Error & Record<string, unknown>;
        kill();
      } else {
        list.push(chunk);
      }
    });
  }
  child.addListener("close", exithandler);
  child.addListener("error", (error: Error & Record<string, unknown>) => {
    failure = error;
    child.stdout?.destroy();
    child.stderr?.destroy();
    exithandler();
  });
  return child;
}

/** The name of the negative `errno`, as `getSystemErrorName` of Node. */
function errnoName(errno: number): string {
  const names = constants.errno as Record<string, number>;
  return Object.keys(names).find((name) => names[name] === -errno) ?? `Unknown system error ${errno}`;
}

/** Run `command` in a shell, as `exec` of Node. */
export function exec(command: string, options?: ExecOptions | ExecCallback, callback?: ExecCallback): ChildProcess;
export function exec(command: string, options?: unknown, callback?: unknown): ChildProcess {
  const normalized = normalizeExecArgs(command, options, callback);
  return execFile(normalized.file, normalized.options, normalized.callback as ExecCallback | undefined);
}

function normalizeExecArgs(command: unknown, options: unknown, callback: unknown) {
  if (typeof command !== "string") throw invalidArgType("command", "of type string", command);
  checkNoNull(command, "command");
  if (typeof options === "function") {
    callback = options;
    options = undefined;
  }
  const settings = { ...(options as Record<string, unknown>) };
  settings.shell = typeof settings.shell === "string" ? settings.shell : true;
  return { file: command, options: settings, callback };
}

/** The promise forms of `exec` and `execFile` for `util.promisify`: `{ stdout, stderr }`, and the `child`. */
function promised(original: (...args: unknown[]) => ChildProcess) {
  const custom = (...args: unknown[]) => {
    const { promise, resolve, reject } = Promise.withResolvers<{ stdout: unknown; stderr: unknown }>();
    (promise as Promise<unknown> & { child?: ChildProcess }).child = original(
      ...args,
      (error: (Error & Record<string, unknown>) | null, stdout: unknown, stderr: unknown) => {
        if (error !== null) reject(Object.assign(error, { stdout, stderr }));
        else resolve({ stdout, stderr });
      },
    );
    return promise;
  };
  Object.defineProperty(custom, "name", { value: original.name });
  Object.defineProperty(original, Symbol.for("nodejs.util.promisify.custom"), { value: custom });
}
promised(exec as (...args: unknown[]) => ChildProcess);
promised(execFile as (...args: unknown[]) => ChildProcess);

/** The result of `spawnSync`. */
type SyncResult = SpawnSyncReturns<Buffer | string>;

/** Run `file` with `args` to its end, as `spawnSync` of Node. */
export function spawnSync(
  file: string,
  args?: readonly string[] | SpawnSyncOptions,
  options?: SpawnSyncOptions,
): SyncResult;
export function spawnSync(file: string, args?: unknown, options?: unknown): SyncResult {
  const normalized = normalizeSpawnArguments(file, args, options);
  const settings = { maxBuffer: MAX_BUFFER, ...normalized.options };
  validateTimeout(settings.timeout);
  if (settings.maxBuffer != null) validateNumber(settings.maxBuffer, "options.maxBuffer", 0);
  const killSignal = killSignalOf(settings.killSignal) ?? signalNumber("SIGTERM");
  const stdio = validStdio(settings.stdio ?? "pipe", true);
  let input: unknown = settings.input;
  const stdinItem = Array.isArray(settings.stdio) ? settings.stdio[0] : undefined;
  if (input == null && (ArrayBuffer.isView(stdinItem) || typeof stdinItem === "string")) input = stdinItem;
  let bytes: Uint8Array | undefined;
  if (input != null) {
    if (typeof input === "string") bytes = Buffer.from(input, (settings.encoding ?? "utf8") as BufferEncoding);
    else if (ArrayBuffer.isView(input)) bytes = new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
    else
      throw invalidArgType(
        "options.stdio[0]",
        "of type string or an instance of Buffer, TypedArray, or DataView",
        input,
      );
  }
  const [argv0, ...rest] = normalized.args;
  const ran = childSpawnSync(
    normalized.file,
    rest,
    argv0 === normalized.file ? undefined : argv0,
    normalized.cwd,
    normalized.envPairs,
    stdioNumbers(stdio),
    normalized.detached,
    settings.uid,
    settings.gid,
    bytes,
    settings.timeout ?? 0,
    killSignal,
    settings.maxBuffer ?? MAX_BUFFER,
  );
  const encoding = settings.encoding && settings.encoding !== "buffer" ? settings.encoding : undefined;
  const text = (chunk: Uint8Array | undefined) => {
    if (chunk === undefined) return null;
    const buffer = Buffer.from(chunk.buffer, chunk.byteOffset, chunk.length);
    return encoding ? buffer.toString(encoding) : buffer;
  };
  const failed = (failure: ProcessFailure) => {
    const error = errnoError(failure, `spawnSync ${normalized.file}`);
    error.path = normalized.file;
    error.spawnargs = normalized.args.slice(1);
    return error;
  };
  if (!("pid" in ran)) {
    return {
      error: failed(ran),
      status: null,
      signal: null,
      output: null,
      pid: 0,
      stdout: undefined,
      stderr: undefined,
    } as unknown as SyncResult;
  }
  const output = [null, text(ran.stdout), text(ran.stderr)];
  const result: Record<string, unknown> = ran.error === undefined ? {} : { error: failed(ran.error) };
  Object.assign(result, {
    status: ran.signal === undefined ? ran.code : null,
    signal: ran.signal ?? null,
    output,
    pid: ran.pid,
    stdout: output[1],
    stderr: output[2],
  });
  return result as unknown as SyncResult;
}

/** The error of a sync run that failed, as `checkExecSyncError` of Node. */
function checkExecSyncError(result: SyncResult, args: string[] | undefined, cmd?: string): Error | undefined {
  if (result.error) return Object.assign(result.error, result);
  if (result.status !== 0) {
    let message = `Command failed: ${cmd || (args ?? []).join(" ")}`;
    if (result.stderr && result.stderr.length > 0) message += `\n${result.stderr.toString()}`;
    return Object.assign(new Error(message), result);
  }
  return undefined;
}

/** Run `file` to its end and give its stdout, as `execFileSync` of Node. */
export function execFileSync(
  file: string,
  args?: readonly string[] | ExecFileOptions,
  options?: ExecFileOptions,
): Buffer | string;
export function execFileSync(file: string, args?: unknown, options?: unknown): Buffer | string {
  const normalized = normalizeExecFileArgs(file, args, options);
  const inheritStderr = !normalized.options.stdio;
  const result = spawnSync(normalized.file, normalized.args, normalized.options);
  if (inheritStderr && result.stderr) processGlobal().stderr.write(result.stderr);
  const error = checkExecSyncError(result, [normalized.options.argv0 || normalized.file, ...normalized.args]);
  if (error) throw error;
  return result.stdout;
}

/** Run `command` in a shell to its end and give its stdout, as `execSync` of Node. */
export function execSync(command: string, options?: ExecOptions): Buffer | string;
export function execSync(command: string, options?: unknown): Buffer | string {
  const normalized = normalizeExecArgs(command, options, null);
  const inheritStderr = !normalized.options.stdio;
  const result = spawnSync(normalized.file, normalized.options);
  if (inheritStderr && result.stderr) processGlobal().stderr.write(result.stderr);
  const error = checkExecSyncError(result, undefined, command);
  if (error) throw error;
  return result.stdout;
}

/** `fork` of Node, which needs the IPC channel that kvik does not have: it throws `ERR_METHOD_NOT_IMPLEMENTED`. */
export function fork(): never {
  throw coded(Error, "ERR_METHOD_NOT_IMPLEMENTED", "The fork() method is not implemented");
}

const childProcess = {
  ChildProcess,
  exec,
  execFile,
  execFileSync,
  execSync,
  fork,
  spawn,
  spawnSync,
};

export default childProcess;
