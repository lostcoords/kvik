/** The native module of `kvik:process`: the programs. Each function takes its arguments by position. */

declare module "kvik:internal/process/native" {
  /** How a program ended. */
  export interface ProcessStatus {
    /** The exit code, or 128 and the number of the signal that ended the program. */
    readonly code: number;
    /** The name of the signal that ended the program, such as `SIGTERM`. */
    readonly signal?: import("kvik:process").Signal;
  }

  /** A spawned program. */
  export interface ProcessChild {
    readonly __processChild: never;
  }

  /** Start a program in its own process group. A program that does not start throws an `Error`. */
  export function processSpawn(
    command: string,
    args: readonly string[],
    cwd: string | undefined,
    env: readonly string[],
    clearEnv: boolean,
    stdout: boolean,
    stderr: boolean,
  ): { readonly child: ProcessChild; readonly pid: number };

  /** The status of the leader of the group at its exit. A failed wait rejects with an `Error`. */
  export function processStatus(child: ProcessChild): Promise<ProcessStatus>;

  /** The next chunk of the stream, or `undefined` at its end, after a close, or without a pipe. */
  export function processRead(child: ProcessChild, stderr: boolean): Promise<Uint8Array<ArrayBuffer> | undefined>;

  /** Close the pipe of the stream. A pending read of it gives `undefined`. */
  export function processClose(child: ProcessChild, stderr: boolean): void;

  /** Send the signal `name` to the group. An unknown name, or a call after the exit of the leader, throws a `TypeError`. */
  export function processKill(child: ProcessChild, name: string): void;

  /**
   * Stop the group: SIGTERM, then SIGKILL after 2 seconds. After the exit of the leader, kill each process that it left
   * in the group.
   */
  export function processStop(child: ProcessChild): void;

  /** The code and the number of the error of a start or a kill that failed, from which JavaScript makes the error of Node. */
  export interface ProcessFailure {
    readonly code: string;
    readonly errno: number;
  }

  /**
   * Start a program for `node:child_process`: the command, its arguments with `argv0` apart, the folder, the whole
   * environment as name and value pairs, `stdio` (-1 for a pipe, -2 for the null device, else a descriptor of kvik to
   * share), `detached`, which makes it lead a new session, and the user and the group. A failed start gives its
   * failure.
   */
  export function childSpawn(
    command: string,
    args: readonly string[],
    argv0: string | undefined,
    cwd: string | undefined,
    env: readonly string[],
    stdio: readonly number[],
    detached: boolean,
    uid: number | undefined,
    gid: number | undefined,
  ): { readonly child: ProcessChild; readonly pid: number } | ProcessFailure;

  /** Write `bytes` to the stdin pipe of `child`, after the writes before. A closed pipe rejects with `EPIPE`. */
  export function childWrite(child: ProcessChild, bytes: Uint8Array): Promise<void>;

  /**
   * Close the stdin pipe of `child`: at once, or after the write in flight. With `destroy`, the write in flight stops
   * and closes the pipe.
   */
  export function childEnd(child: ProcessChild, destroy: boolean): void;

  /** Make the wait of `processStatus` for `child` keep the event loop alive or not, as `ref` and `unref` of Node. */
  export function childRef(child: ProcessChild, referenced: boolean): void;

  /**
   * Run a program to its end, as `spawnSync` of Node: the arguments of `childSpawn`, then the bytes for stdin, the
   * timeout in milliseconds or 0, the number of the signal for a program past a limit, and the most bytes of the
   * outputs together, 0 for no limit. `error` is `ETIMEDOUT` or `ENOBUFS` for a program killed past a limit, or the
   * failed write of the input.
   */
  export function childSpawnSync(
    command: string,
    args: readonly string[],
    argv0: string | undefined,
    cwd: string | undefined,
    env: readonly string[],
    stdio: readonly number[],
    detached: boolean,
    uid: number | undefined,
    gid: number | undefined,
    input: Uint8Array | undefined,
    timeout: number,
    killSignal: number,
    maxBuffer: number,
  ):
    | {
        readonly pid: number;
        readonly code: number;
        readonly signal: import("kvik:process").Signal | undefined;
        readonly stdout: Uint8Array<ArrayBuffer> | undefined;
        readonly stderr: Uint8Array<ArrayBuffer> | undefined;
        readonly error?: ProcessFailure;
      }
    | ProcessFailure;

  /** The value of the variable `name` of the process. `undefined` when it is missing or its value is not valid Unicode. */
  export function processEnv(name: string): string | undefined;

  /** The arguments of the script, which the host gives. */
  export function processArgs(): string[];

  /** The exit code of the normal end. */
  export function processExitCode(): number;

  /** Set the exit code of the normal end. `code` is an integer from -(2 ** 31) to 2 ** 31 - 1. */
  export function processSetExitCode(code: number): void;

  /** End the process with `code`, an integer as for `processSetExitCode`. It returns only when the function of the host does not end the process. */
  export function processExit(code: number): void;

  /** The arguments of `process.argv`: the path of the executable, the path of the main module, and the arguments. */
  export function processArgv(): string[];

  /** The variables of the environment that are valid Unicode, as pairs of a name and a value, one after the other. */
  export function processEnvironment(): string[];

  /** The facts of the process that do not change. */
  export function processFacts(): {
    readonly pid: number;
    readonly ppid: number;
    readonly platform: string;
    readonly arch: string;
    readonly execPath: string;
    readonly uid: number;
    readonly gid: number;
    readonly euid: number;
    readonly egid: number;
    readonly argv0: string;
    readonly version: string;
  };

  /** The working folder. A failure throws the `Error` of Node. */
  export function processCwd(): string;

  /** Change the working folder to `folder`. A failure throws the `Error` of Node, which names both folders. */
  export function processChdir(folder: string): void;

  /** The number of the signal `name`, such as `SIGTERM`, or `undefined` for an unknown name. */
  export function processSignal(name: string): number | undefined;

  /** Send the signal `signal` to the process `pid`, or test it with 0, and give the code and the number of a failure. */
  export function processKillPid(
    pid: number,
    signal: number,
  ): { readonly code: string; readonly errno: number } | undefined;

  /** Write `bytes` to `fd`: the stdout and the stderr of kvik through their buffers, flushed, and any other at once. */
  export function processWrite(bytes: Uint8Array, fd: number): void;

  /** The kind of the descriptor `fd`, as `uv_guess_handle` of libuv. */
  export function processHandleType(fd: number): "TTY" | "PIPE" | "TCP" | "FILE" | "UNKNOWN";

  /** Set the mode of the terminal `fd`: 0 normal, 1 raw as `setRawMode(true)` of Node, 2 the full raw mode of `io`. */
  export function processSetRawMode(fd: number, mode: number): ProcessFailure | undefined;

  /** Read the next chunk from fd 0, or `undefined` at EOF or after close. A failure rejects with the `Error` of Node. */
  export function processStdinRead(): Promise<Uint8Array<ArrayBuffer> | undefined>;

  /** Cancel any pending `processStdinRead` while keeping fd 0 open for a later `resume`. */
  export function processStdinPause(): void;

  /** Stop reading fd 0 for this runtime and cancel any pending `processStdinRead`. */
  export function processStdinClose(): void;

  /** The size of the terminal `fd`, or `undefined` when it is no terminal. */
  export function processTerminal(fd: number): { readonly columns?: number; readonly rows?: number } | undefined;

  /** The seconds and the nanoseconds of a monotonic clock. */
  export function processHrtime(): [seconds: number, nanoseconds: number];

  /**
   * Receive the signal `name`, such as `SIGINT`, for the rest of the runtime, once for each name. Each one calls the
   * signal hook; one that no listener hears acts as the default of the system. An unknown name does nothing. A signal
   * that the system cannot catch, such as `SIGKILL`, gives the code and the number of `EINVAL`.
   */
  export function processWatchSignal(name: string): { readonly code: string; readonly errno: number } | undefined;

  /**
   * Give the signal `name` the default action of the system while it has no listener, as libuv does after the last
   * one; the next `processWatchSignal` gives its watch back. A name without a watch does nothing.
   */
  export function processUnwatchSignal(name: string): void;

  /** Call `hook` with the name and the number of each signal that a watch receives. */
  export function processSetSignalHook(hook: (name: string, number: number) => void): void;

  /** Call `hook` with `beforeExit` and then `exit` at the end of the program; `code` becomes the exit code first when it is 0. */
  export function processSetExitHook(hook: (event: "beforeExit" | "exit", code: number | undefined) => void): void;

  /** The bytes of the process: resident on Linux, else allocated by the engine, and the heap of the engine. */
  export function processMemory(): { readonly rss: number; readonly heapTotal: number; readonly heapUsed: number };

  /** The file mode creation mask; with `mask`, set it. Give the mask before the call. */
  export function processUmask(mask: number | undefined): number;

  /** The resident bytes of the process where the system gives them cheaply (Linux), else `undefined`. */
  export function processResident(): number | undefined;
}
