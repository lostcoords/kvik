/**
 * The child processes of Node: `spawn`, `exec`, `execFile`, and their sync forms. A child's pipes are streams of
 * `node:stream`. There is no IPC channel, so `fork` throws. `child_process` is the bare name.
 */
declare module "node:child_process" {
  import type { BufferEncoding } from "node:buffer";
  import type { EventEmitter } from "node:events";
  import type { Readable, Writable } from "node:stream";

  /** What a standard stream of a child is: a pipe, the null device, the stream of kvik, or a descriptor. */
  export type StdioOption = "pipe" | "overlapped" | "ignore" | "inherit" | number | null | undefined | { fd: number };

  export interface SpawnOptions {
    cwd?: string | URL;
    env?: Record<string, string | undefined>;
    argv0?: string;
    stdio?: "pipe" | "overlapped" | "ignore" | "inherit" | StdioOption[];
    detached?: boolean;
    shell?: boolean | string;
    signal?: AbortSignal;
    timeout?: number;
    killSignal?: string | number;
    uid?: number;
    gid?: number;
    windowsHide?: boolean;
  }

  export interface SpawnSyncOptions extends SpawnOptions {
    input?: string | ArrayBufferView;
    maxBuffer?: number;
    encoding?: BufferEncoding | "buffer" | null;
  }

  export interface ExecFileOptions extends SpawnSyncOptions {}
  export interface ExecOptions extends ExecFileOptions {}

  export interface SpawnSyncReturns<T> {
    pid: number;
    output: (T | null)[] | null;
    stdout: T;
    stderr: T;
    status: number | null;
    signal: string | null;
    error?: Error;
  }

  /** A child process: an `EventEmitter` of `spawn`, `exit`, `close`, and `error`. */
  export class ChildProcess extends EventEmitter {
    pid: number | undefined;
    stdin: Writable | null;
    stdout: Readable | null;
    stderr: Readable | null;
    stdio: [Writable | null, Readable | null, Readable | null];
    exitCode: number | null;
    signalCode: string | null;
    killed: boolean;
    connected: boolean;
    spawnfile: string;
    spawnargs: string[];
    kill(signal?: string | number): boolean;
    ref(): void;
    unref(): void;
    [Symbol.dispose](): void;
  }

  type Callback = (error: Error | null, stdout: string | Buffer, stderr: string | Buffer) => void;

  export function spawn(file: string, args?: readonly string[] | SpawnOptions, options?: SpawnOptions): ChildProcess;
  export function exec(command: string, options?: ExecOptions | Callback, callback?: Callback): ChildProcess;
  export function execFile(
    file: string,
    args?: readonly string[] | ExecFileOptions | Callback | null,
    options?: ExecFileOptions | Callback | null,
    callback?: Callback,
  ): ChildProcess;
  export function spawnSync(
    file: string,
    args?: readonly string[] | SpawnSyncOptions,
    options?: SpawnSyncOptions,
  ): SpawnSyncReturns<Buffer | string>;
  export function execFileSync(
    file: string,
    args?: readonly string[] | ExecFileOptions,
    options?: ExecFileOptions,
  ): Buffer | string;
  export function execSync(command: string, options?: ExecOptions): Buffer | string;
  /** Throws `ERR_METHOD_NOT_IMPLEMENTED`: kvik has no IPC channel. */
  export function fork(...args: unknown[]): never;

  const childProcess: {
    readonly ChildProcess: typeof ChildProcess;
    readonly exec: typeof exec;
    readonly execFile: typeof execFile;
    readonly execFileSync: typeof execFileSync;
    readonly execSync: typeof execSync;
    readonly fork: typeof fork;
    readonly spawn: typeof spawn;
    readonly spawnSync: typeof spawnSync;
  };
  export default childProcess;
}

declare module "child_process" {
  export * from "node:child_process";
  export { default } from "node:child_process";
}
