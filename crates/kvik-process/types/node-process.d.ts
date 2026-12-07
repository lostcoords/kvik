/**
 * The `process` of Node, as `node:process` and the global `process` give it. `version` is the version of Node that kvik
 * follows, and `versions.kvik` the one of kvik. `env` is a copy of the environment at the start, whose values are
 * strings. `stdout` and `stderr` write as `console` does, and have `isTTY`, `columns`, and `rows` on a terminal.
 */
declare module "node:process" {
  import type { EventEmitter } from "node:events";

  /** `process.stdout` and `process.stderr`. */
  interface OutputStream extends EventEmitter {
    readonly fd: 1 | 2;
    readonly writable: true;
    /** `true` on a terminal, and else missing. */
    readonly isTTY?: true;
    readonly columns?: number;
    readonly rows?: number;
    /** Write `chunk`, a string in `encoding` (UTF-8 by default) or bytes, and call `callback` after it. */
    write: (chunk: string | Uint8Array, encoding?: string | (() => void), callback?: () => void) => boolean;
    end: (chunk?: string | Uint8Array | (() => void), encoding?: string | (() => void), callback?: () => void) => this;
  }

  /** `process.stdin`: its descriptor, and `isTTY` on a terminal. */
  interface InputStream extends EventEmitter {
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
    /** The path of the executable, the path of the main module, and the arguments of the program. */
    argv: string[];
    readonly execArgv: string[];
    env: Record<string, string | undefined>;
    readonly stdin: InputStream;
    readonly stdout: OutputStream;
    readonly stderr: OutputStream;
    /** The exit code at the normal end: an integer, a text of one, or `undefined`. */
    exitCode: number | string | null | undefined;
    cwd: () => string;
    chdir: (directory: string) => void;
    getuid: () => number;
    getgid: () => number;
    geteuid: () => number;
    getegid: () => number;
    nextTick: <A extends unknown[]>(callback: (...args: A) => void, ...args: A) => void;
    emitWarning: (
      warning: string | Error,
      type?: string | { type?: string; code?: string; detail?: string },
      code?: string,
    ) => void;
    hrtime: ((previous?: readonly [number, number]) => [number, number]) & { bigint: () => bigint };
    uptime: () => number;
    /**
     * The bytes of the process: `rss` from the system on Linux, else the bytes that the engine allocated, and the heap
     * of the engine. kvik counts no `external` or `arrayBuffers` bytes apart.
     */
    memoryUsage: (() => {
      rss: number;
      heapTotal: number;
      heapUsed: number;
      external: number;
      arrayBuffers: number;
    }) & { rss: () => number };
    /** The file mode creation mask, and with `mask`, a number or a text of an octal number, set it and give the old one. */
    umask: (mask?: number | string) => number;
    /** Send `signal`, a name or a number, to the process `pid`. */
    kill: (pid: number, signal?: string | number) => true;
    /** Emit `exit`, and end the process with `code`, else with `exitCode`, else with 0. */
    exit: (code?: number | string | null) => never;
  }

  const process: NodeProcess;
  export const argv: NodeProcess["argv"];
  export const argv0: NodeProcess["argv0"];
  export const arch: NodeProcess["arch"];
  export const chdir: NodeProcess["chdir"];
  export const cwd: NodeProcess["cwd"];
  export const emitWarning: NodeProcess["emitWarning"];
  export const env: NodeProcess["env"];
  export const execArgv: NodeProcess["execArgv"];
  export const execPath: NodeProcess["execPath"];
  export const exit: NodeProcess["exit"];
  export const getegid: NodeProcess["getegid"];
  export const geteuid: NodeProcess["geteuid"];
  export const getgid: NodeProcess["getgid"];
  export const getuid: NodeProcess["getuid"];
  export const hrtime: NodeProcess["hrtime"];
  export const kill: NodeProcess["kill"];
  export const memoryUsage: NodeProcess["memoryUsage"];
  export const nextTick: NodeProcess["nextTick"];
  export const pid: NodeProcess["pid"];
  export const platform: NodeProcess["platform"];
  export const ppid: NodeProcess["ppid"];
  export const release: NodeProcess["release"];
  export const stderr: NodeProcess["stderr"];
  export const stdin: NodeProcess["stdin"];
  export const stdout: NodeProcess["stdout"];
  export const title: NodeProcess["title"];
  export const umask: NodeProcess["umask"];
  export const uptime: NodeProcess["uptime"];
  export const version: NodeProcess["version"];
  export const versions: NodeProcess["versions"];
  export default process;
}

declare module "process" {
  export * from "node:process";
  export { default } from "node:process";
}

/** The `process` of Node. */
declare var process: import("node:process").NodeProcess;
