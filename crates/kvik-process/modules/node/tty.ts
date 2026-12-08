/**
 * The code of `node:tty`: `isatty`, `ReadStream` with `setRawMode`, and `WriteStream` with its size, its colors, and
 * the cursor helpers of `node:readline`, as `lib/tty.js` of Node 26 has them. The streams are a `Readable` and a
 * `Writable` of `node:stream`, not sockets. A `ReadStream` reads fd 0 only.
 */

import { importSync } from "kvik:internal/native";
import { coded, invalidArgValue } from "kvik:internal/node/errors";
import { validateInteger } from "kvik:internal/node/validators";
import { processHandleType, processSetRawMode, processTerminal, processWrite } from "kvik:internal/process/native";
import { stdinReader } from "kvik:internal/process/stdin";
import { Readable, Writable } from "node:stream";

/** Whether `fd` is a terminal. */
export function isatty(fd: unknown): boolean {
  return (
    Number.isInteger(fd) &&
    (fd as number) >= 0 &&
    (fd as number) <= 2_147_483_647 &&
    processTerminal(fd as number) !== undefined
  );
}

/** The `SystemError` of Node for a terminal that does not start. */
function initFailed(reason: string): Error {
  const error = coded(Error, "ERR_TTY_INIT_FAILED", `TTY initialization failed: ${reason}`);
  error.name = "SystemError";
  const info = { errno: -22, code: "EINVAL", message: "invalid argument", syscall: "uv_tty_init" };
  return Object.assign(error, { info, errno: -22, syscall: "uv_tty_init" });
}

/** Check `fd` as `uv_tty_init` of libuv: a file or an unknown descriptor fails, and a pipe or a socket is taken. */
function checkTerminal(fd: unknown): asserts fd is number {
  if ((fd as number) >> 0 !== fd || (fd as number) < 0) {
    throw coded(RangeError, "ERR_INVALID_FD", `"fd" must be a positive integer: ${fd}`);
  }
  const type = processHandleType(fd);
  if (type === "FILE" || type === "UNKNOWN") throw initFailed("uv_tty_init returned EINVAL (invalid argument)");
}

/** The descriptor of each stream of a terminal. Node keeps it in the handle of the stream, not in `fd`. */
const descriptors = new WeakMap<object, number>();

export interface ReadStream extends Readable {
  isRaw: boolean;
  rawMode: false | "raw" | "io";
  isTTY: true;
  setRawMode: (mode: boolean | "raw" | "io") => this;
}

interface ReadStreamConstructor {
  new (fd: number, options?: object): ReadStream;
  (fd: number, options?: object): ReadStream;
  readonly prototype: ReadStream;
}

/** The input of a terminal: a `Readable` of fd 0 with `setRawMode`. */
export const ReadStream = function ReadStream(this: ReadStream, fd: number, options?: object) {
  if (!(this instanceof ReadStream)) return new (ReadStream as unknown as new (fd: number) => ReadStream)(fd);
  checkTerminal(fd);
  if (fd !== 0) {
    throw initFailed("kvik reads a terminal on fd 0 only");
  }
  const reader = stdinReader();
  (Readable as unknown as { call: (self: object, options: object) => void }).call(this, {
    highWaterMark: 0,
    ...options,
    ...reader.options,
  });
  reader.attach(this);
  descriptors.set(this, fd);
  this.isRaw = false;
  this.rawMode = false;
  this.isTTY = true;
  return this;
} as unknown as ReadStreamConstructor;
Object.setPrototypeOf(ReadStream.prototype, Readable.prototype);
Object.setPrototypeOf(ReadStream, Readable);

const RAW_MODES = { raw: 1, io: 2 } as const;

/** Make the terminal raw, as `setRawMode` of Node: `true` or `"raw"`, `"io"`, or `false` for the normal mode. */
ReadStream.prototype.setRawMode = function setRawMode(this: ReadStream, mode: unknown) {
  let rawMode: false | "raw" | "io";
  if (mode === "io" || mode === "raw") rawMode = mode;
  else if (typeof mode === "string") throw invalidArgValue("mode", mode, "must be true, false, 'raw', or 'io'");
  else rawMode = mode ? "raw" : false;
  const failure = processSetRawMode(descriptors.get(this) as number, rawMode === false ? 0 : RAW_MODES[rawMode]);
  if (failure !== undefined) {
    this.emit(
      "error",
      Object.assign(new Error(`setRawMode ${failure.code}`), {
        errno: failure.errno,
        code: failure.code,
        syscall: "setRawMode",
      }),
    );
    return this;
  }
  this.isRaw = rawMode !== false;
  this.rawMode = rawMode;
  return this;
};

export interface WriteStream extends Writable {
  columns: number;
  rows: number;
  readonly isTTY: true;
  _isStdio?: boolean;
  getWindowSize: () => [number, number];
  getColorDepth: (env?: Record<string, string | undefined>) => number;
  hasColors: (count?: number | Record<string, string | undefined>, env?: Record<string, string | undefined>) => boolean;
  clearLine: (dir: -1 | 0 | 1, callback?: () => void) => boolean;
  clearScreenDown: (callback?: () => void) => boolean;
  cursorTo: (x: number, y?: number | (() => void), callback?: () => void) => boolean;
  moveCursor: (dx: number, dy: number, callback?: () => void) => boolean;
}

interface WriteStreamConstructor {
  new (fd: number): WriteStream;
  (fd: number): WriteStream;
  readonly prototype: WriteStream;
}

/** The output of a terminal: a `Writable` whose writes are synchronous, with the size and the colors of the terminal. */
export const WriteStream = function WriteStream(this: WriteStream, fd: number) {
  if (!(this instanceof WriteStream)) return new (WriteStream as unknown as new (fd: number) => WriteStream)(fd);
  checkTerminal(fd);
  (Writable as unknown as { call: (self: object, options: object) => void }).call(this, {
    write(chunk: Uint8Array, _encoding: string, callback: (error?: Error | null) => void) {
      try {
        processWrite(chunk, fd);
      } catch (error) {
        callback(error as Error);
        return;
      }
      callback();
    },
  });
  descriptors.set(this, fd);
  const size = processTerminal(fd);
  this.columns = size?.columns ?? 0;
  this.rows = size?.rows ?? 0;
  return this;
} as unknown as WriteStreamConstructor;
Object.setPrototypeOf(WriteStream.prototype, Writable.prototype);
Object.setPrototypeOf(WriteStream, Writable);

const COLORS_2 = 1;
const COLORS_16 = 4;
const COLORS_256 = 8;
const COLORS_16m = 24;

const TERM_ENVS: Record<string, number> = {
  eterm: COLORS_16,
  cons25: COLORS_16,
  console: COLORS_16,
  cygwin: COLORS_16,
  dtterm: COLORS_16,
  gnome: COLORS_16,
  hurd: COLORS_16,
  jfbterm: COLORS_16,
  konsole: COLORS_16,
  kterm: COLORS_16,
  mlterm: COLORS_16,
  mosh: COLORS_16m,
  putty: COLORS_16,
  st: COLORS_16,
  "rxvt-unicode-24bit": COLORS_16m,
  terminator: COLORS_16m,
  "xterm-kitty": COLORS_16m,
};

const CI_ENVS: [string, number][] = [
  ["APPVEYOR", COLORS_256],
  ["BUILDKITE", COLORS_256],
  ["CIRCLECI", COLORS_16m],
  ["DRONE", COLORS_256],
  ["GITEA_ACTIONS", COLORS_16m],
  ["GITHUB_ACTIONS", COLORS_16m],
  ["GITLAB_CI", COLORS_256],
  ["TRAVIS", COLORS_256],
];

const TERM_ENVS_REG_EXP = [
  /ansi/,
  /color/,
  /linux/,
  /direct/,
  /^con[0-9]*x[0-9]/,
  /^rxvt/,
  /^screen/,
  /^xterm/,
  /^vt100/,
  /^vt220/,
];

type Environment = Record<string, string | undefined>;

const processGlobal = () =>
  (
    globalThis as unknown as {
      process: {
        env: Environment;
        emitWarning: (message: string, type: string) => void;
        on: (name: string, listener: () => void) => void;
      };
    }
  ).process;

let warned = false;

/** Warn once that `FORCE_COLOR` wins over `NODE_DISABLE_COLORS` and `NO_COLOR`. */
function warnOnDeactivatedColors(env: Environment): void {
  if (warned) return;
  let name = "";
  if (env.NODE_DISABLE_COLORS !== undefined && env.NODE_DISABLE_COLORS !== "") name = "NODE_DISABLE_COLORS";
  if (env.NO_COLOR !== undefined && env.NO_COLOR !== "") name += `${name === "" ? "" : "' and '"}NO_COLOR`;
  if (name !== "") {
    processGlobal().emitWarning(`The '${name}' env is ignored due to the 'FORCE_COLOR' env being set.`, "Warning");
    warned = true;
  }
}

/** The bits of color of the terminal by `env`, as `getColorDepth` of Node: 1, 4, 8, or 24. */
function getColorDepth(env: Environment = processGlobal().env): number {
  if (env.FORCE_COLOR !== undefined) {
    const forced: Record<string, number> = {
      "": COLORS_16,
      "1": COLORS_16,
      true: COLORS_16,
      "2": COLORS_256,
      "3": COLORS_16m,
    };
    const depth = forced[env.FORCE_COLOR];
    if (depth === undefined) return COLORS_2;
    warnOnDeactivatedColors(env);
    return depth;
  }
  if (
    (env.NODE_DISABLE_COLORS !== undefined && env.NODE_DISABLE_COLORS !== "") ||
    (env.NO_COLOR !== undefined && env.NO_COLOR !== "") ||
    env.TERM === "dumb"
  ) {
    return COLORS_2;
  }
  if (env.TMUX) return COLORS_16m;
  if (Object.hasOwn(env, "TF_BUILD") && Object.hasOwn(env, "AGENT_NAME")) return COLORS_16;
  if (Object.hasOwn(env, "CI")) {
    for (const [name, colors] of CI_ENVS) if (Object.hasOwn(env, name)) return colors;
    return env.CI_NAME === "codeship" ? COLORS_256 : COLORS_2;
  }
  if ("TEAMCITY_VERSION" in env) {
    return /^(9\.(0*[1-9]\d*)\.|\d{2,}\.)/.test(env.TEAMCITY_VERSION ?? "") ? COLORS_16 : COLORS_2;
  }
  switch (env.TERM_PROGRAM) {
    case "iTerm.app":
      return !env.TERM_PROGRAM_VERSION || /^[0-2]\./.test(env.TERM_PROGRAM_VERSION) ? COLORS_256 : COLORS_16m;
    case "HyperTerm":
    case "MacTerm":
      return COLORS_16m;
    case "Apple_Terminal":
      return COLORS_256;
  }
  if (env.COLORTERM === "truecolor" || env.COLORTERM === "24bit") return COLORS_16m;
  if (env.TERM) {
    if (/truecolor/.test(env.TERM)) return COLORS_16m;
    if (/^xterm-256/.test(env.TERM)) return COLORS_256;
    const term = env.TERM.toLowerCase();
    if (TERM_ENVS[term]) return TERM_ENVS[term];
    if (TERM_ENVS_REG_EXP.some((pattern) => pattern.test(term))) return COLORS_16;
  }
  return env.COLORTERM ? COLORS_16 : COLORS_2;
}

/** Whether the terminal shows `count` colors, 16 by default, as `hasColors` of Node. */
function hasColors(count?: unknown, env?: Environment): boolean {
  if (env === undefined && (count === undefined || (typeof count === "object" && count !== null))) {
    env = count as Environment | undefined;
    count = 16;
  } else {
    validateInteger(count, "count", 2);
  }
  return (count as number) <= 2 ** getColorDepth(env);
}

type Callback = () => void;
type Readline = {
  cursorTo: (stream: Writable, x: number, y?: number | Callback, callback?: Callback) => boolean;
  moveCursor: (stream: Writable, dx: number, dy: number, callback?: Callback) => boolean;
  clearLine: (stream: Writable, dir: number, callback?: Callback) => boolean;
  clearScreenDown: (stream: Writable, callback?: Callback) => boolean;
};
const readline = () => importSync<Readline>("node:readline");

Object.assign(WriteStream.prototype, {
  isTTY: true,
  getColorDepth,
  hasColors,
  /** Read the size of the terminal again, and emit `resize` when it changed. */
  _refreshSize(this: WriteStream) {
    const size = processTerminal(descriptors.get(this) as number);
    const columns = size?.columns ?? 0;
    const rows = size?.rows ?? 0;
    if (this.columns !== columns || this.rows !== rows) {
      this.columns = columns;
      this.rows = rows;
      this.emit("resize");
    }
  },
  cursorTo(this: WriteStream, x: number, y?: number | Callback, callback?: Callback) {
    return readline().cursorTo(this, x, y, callback);
  },
  moveCursor(this: WriteStream, dx: number, dy: number, callback?: Callback) {
    return readline().moveCursor(this, dx, dy, callback);
  },
  clearLine(this: WriteStream, dir: number, callback?: Callback) {
    return readline().clearLine(this, dir, callback);
  },
  clearScreenDown(this: WriteStream, callback?: Callback) {
    return readline().clearScreenDown(this, callback);
  },
  getWindowSize(this: WriteStream) {
    return [this.columns, this.rows];
  },
});

const tty = { isatty, ReadStream, WriteStream };
export default tty;
