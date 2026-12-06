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
}
