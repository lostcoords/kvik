/** The code of the public module `kvik:process`. Its declaration is `types/process.d.ts`, and `type-tests/modules.ts` compares the two. */

import { osError } from "kvik:internal/errors";
import { integerOf } from "kvik:internal/numbers";
import {
  type ProcessChild,
  processArgs,
  processClose,
  processEnv,
  processExit,
  processExitCode,
  processKill,
  processRead,
  processSetExitCode,
  processSpawn,
  processStatus,
  processStop,
} from "kvik:internal/process/native";
import { addAbortStep } from "kvik:internal/web/events";
import { isDisturbed, ReadableStream, readAll } from "kvik:internal/web/streams";
import type { ChildProcess, CommandOptions, CommandOutput, CommandStatus, Signal } from "kvik:process";

export const env = { get: (name: string): string | undefined => processEnv(name) };

export const args: readonly string[] = Object.freeze(processArgs());

/** The least and the greatest exit code: the range of an `i32`, which the host takes. */
const MIN_EXIT_CODE = -(2 ** 31);
const MAX_EXIT_CODE = 2 ** 31 - 1;

/**
 * `value` when it is an exit code: an integer in the range of an `i32`, as `Deno.exitCode` checks it.
 *
 * @param value The value to check.
 * @returns `value`.
 */
function exitCodeOf(value: unknown): number {
  return integerOf("Exit code", value, MIN_EXIT_CODE, MAX_EXIT_CODE);
}

export function exit(code?: number): never {
  processExit(code === undefined ? processExitCode() : exitCodeOf(code));
  throw new Error("The host did not end the process");
}

interface Request {
  command: string;
  args: readonly string[];
  cwd: string | undefined;
  env: Readonly<Record<string, string>>;
  clearEnv: boolean;
  stdout: boolean;
  stderr: boolean;
}

/** Throw a `TypeError` when a field of `request` has a wrong type, as Deno does at the start. */
function checkRequest(request: Request): void {
  if (typeof request.command !== "string") throw new TypeError("The command must be a string");
  if (!Array.isArray(request.args) || request.args.some((arg) => typeof arg !== "string")) {
    throw new TypeError("The option args must be an array of strings");
  }
  if (request.cwd !== undefined && typeof request.cwd !== "string") {
    throw new TypeError("The option cwd must be a string");
  }
  const env: unknown = request.env;
  if (typeof env !== "object" || env === null || Object.values(env).some((value) => typeof value !== "string")) {
    throw new TypeError("The option env must be an object with string values");
  }
}

export class Command {
  readonly #request: Request;
  readonly #signal: AbortSignal | undefined;

  constructor(command: string, options: CommandOptions = {}) {
    this.#request = {
      command,
      args: options.args ?? [],
      cwd: options.cwd,
      env: options.env ?? {},
      clearEnv: options.clearEnv ?? false,
      stdout: options.stdout !== "null",
      stderr: options.stderr !== "null",
    };
    this.#signal = options.signal;
  }

  async output(): Promise<CommandOutput> {
    return this.spawn().output();
  }

  spawn(): ChildProcess {
    this.#signal?.throwIfAborted();
    checkRequest(this.#request);
    let spawned: ReturnType<typeof processSpawn>;
    try {
      spawned = processSpawn(
        this.#request.command,
        this.#request.args,
        this.#request.cwd,
        Object.entries(this.#request.env).flat(),
        this.#request.clearEnv,
        this.#request.stdout,
        this.#request.stderr,
      );
    } catch (error) {
      throw osError(error);
    }
    return new Child(spawned.child, spawned.pid, this.#request, this.#signal);
  }
}

/** `value`, or the `TypeError` of Deno for the stream `name` that is not piped. */
function piped<T>(name: "stdout" | "stderr", value: T | undefined): T {
  if (value === undefined) throw new TypeError(`Cannot get '${name}': '${name}' is not piped`);
  return value;
}

/** The stream of the output pipe `name` of `child`, and the promise of its end: a last read, a failure, or a cancel. */
function outputStream(
  child: ProcessChild,
  name: "stdout" | "stderr",
): { readonly stream: ReadableStream<Uint8Array<ArrayBuffer>>; readonly ended: Promise<void> } {
  const ended = Promise.withResolvers<void>();
  const stream = new ReadableStream<Uint8Array<ArrayBuffer>>(
    {
      pull: async (controller: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>>) => {
        const chunk = await processRead(child, name === "stderr").catch((error: unknown) => {
          ended.resolve();
          throw error;
        });
        if (chunk !== undefined) return controller.enqueue(chunk);
        ended.resolve();
        controller.close();
      },
      cancel: () => {
        ended.resolve();
        processClose(child, name === "stderr");
      },
    },
    { highWaterMark: 0 },
  );
  return { stream, ended: ended.promise };
}

class Child implements ChildProcess {
  readonly pid: number;
  readonly status: Promise<CommandStatus>;
  readonly #native: ProcessChild;
  readonly #stdout: ReadableStream<Uint8Array<ArrayBuffer>> | undefined;
  readonly #stderr: ReadableStream<Uint8Array<ArrayBuffer>> | undefined;

  constructor(native: ProcessChild, pid: number, request: Request, signal: AbortSignal | undefined) {
    this.#native = native;
    this.pid = pid;
    this.status = processStatus(native).then((status) =>
      Object.freeze({ success: status.code === 0, code: status.code, signal: status.signal ?? null }),
    );
    const stdout = request.stdout ? outputStream(native, "stdout") : undefined;
    const stderr = request.stderr ? outputStream(native, "stderr") : undefined;
    this.#stdout = stdout?.stream;
    this.#stderr = stderr?.stream;
    if (signal !== undefined) {
      const removeStep = addAbortStep(signal, () => processStop(native));
      const settled = () =>
        Promise.all(
          [stdout, stderr].map((output) => (output && isDisturbed(output.stream) ? output.ended : undefined)),
        );
      void this.status.then(settled, settled).then(removeStep);
    }
  }

  get stdout(): ReadableStream<Uint8Array<ArrayBuffer>> {
    return piped("stdout", this.#stdout);
  }

  get stderr(): ReadableStream<Uint8Array<ArrayBuffer>> {
    return piped("stderr", this.#stderr);
  }

  async output(): Promise<CommandOutput> {
    if (this.#stdout?.locked === true) throw new TypeError("Cannot collect output: 'stdout' is locked");
    if (this.#stderr?.locked === true) throw new TypeError("Cannot collect output: 'stderr' is locked");
    const [stdout, stderr, status] = await Promise.all([
      this.#stdout && readAll(this.#stdout),
      this.#stderr && readAll(this.#stderr),
      this.status,
    ]);
    return Object.freeze({
      ...status,
      get stdout() {
        return piped("stdout", stdout);
      },
      get stderr() {
        return piped("stderr", stderr);
      },
    });
  }

  kill(signo: Signal = "SIGTERM"): void {
    processKill(this.#native, signo);
  }

  async [Symbol.asyncDispose](): Promise<void> {
    processStop(this.#native);
    await this.status;
  }
}

const process = {
  args,
  env,
  exit,
  Command,
  get exitCode(): number {
    return processExitCode();
  },
  set exitCode(value: number) {
    processSetExitCode(exitCodeOf(value));
  },
};

export default process;
