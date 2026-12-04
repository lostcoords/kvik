// The native module of `kvik:process`: the programs of crates/kvik-process/src/process.rs. A tuple argument crosses as
// JSON, so an `undefined` item reaches Rust as `null`, and an optional item can take `undefined`.

declare module "kvik:internal/process/native" {
  /** What `processSpawn` starts: a program with its arguments, without a shell. */
  export interface ProcessRequest {
    readonly command: string;
    readonly args: readonly string[];
    /** The folder of the program, or the working folder of the process. */
    readonly cwd: string | undefined;
    readonly env: Readonly<Record<string, string>>;
    readonly clearEnv: boolean;
    /** Whether the runtime pipes stdout, and stderr. A stream without a pipe goes to the null device. The program gets no input. */
    readonly stdout: boolean;
    readonly stderr: boolean;
  }

  /** How a program ended. */
  export interface ProcessStatus {
    /** The exit code, or 128 and the number of the signal that ended the program. */
    readonly code: number;
    /** The name of the signal that ended the program, such as `SIGTERM`. */
    readonly signal: import("kvik:process").Signal | null;
  }

  /** A spawned program. A free of the child stops a program that still runs. */
  export interface ProcessChild {
    readonly __processChild: never;
  }

  /** Start `request` in its own process group. A program that does not start throws an `Error`. */
  export function processSpawn(request: ProcessRequest): { readonly child: ProcessChild; readonly pid: number };

  /** The status of the leader of the group at its exit. A failed wait rejects with an `Error`. */
  export function processStatus(child: ProcessChild): Promise<ProcessStatus>;

  /** The next chunk of the stream, or `undefined` at its end, after a close, or without a pipe. */
  export function processRead(
    child: ProcessChild,
    stream: "stdout" | "stderr",
  ): Promise<Uint8Array<ArrayBuffer> | undefined>;

  /** Close the pipe of the stream. A pending read of it gives `undefined`. */
  export function processClose(child: ProcessChild, stream: "stdout" | "stderr"): void;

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

  /** Set the exit code of the normal end. `code` is an integer. */
  export function processSetExitCode(code: number): void;

  /** End the process with `code`. It returns only when the function of the host does not end the process. */
  export function processExit(code: number): void;
}
