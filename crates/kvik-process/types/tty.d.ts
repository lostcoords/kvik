/** The terminals of Node: `isatty`, `ReadStream`, and `WriteStream`. `tty` is the bare name. */
declare module "node:tty" {
  import type { Readable, Writable } from "node:stream";

  export function isatty(fd: number): boolean;

  /** The input of a terminal, on fd 0. */
  export class ReadStream extends Readable {
    constructor(fd: number, options?: object);
    isRaw: boolean;
    rawMode: false | "raw" | "io";
    readonly isTTY: true;
    /** Make the terminal raw: `true` or `"raw"`, `"io"`, or `false` for the normal mode. */
    setRawMode(mode: boolean | "raw" | "io"): this;
  }

  /** The output of a terminal: its writes are synchronous. `resize` comes after a change of its size. */
  export class WriteStream extends Writable {
    constructor(fd: number);
    columns: number;
    rows: number;
    readonly isTTY: true;
    getColorDepth(env?: Record<string, string | undefined>): number;
    hasColors(count?: number | Record<string, string | undefined>, env?: Record<string, string | undefined>): boolean;
    getWindowSize(): [number, number];
    cursorTo(x: number, y?: number | (() => void), callback?: () => void): boolean;
    moveCursor(dx: number, dy: number, callback?: () => void): boolean;
    clearLine(dir: -1 | 0 | 1, callback?: () => void): boolean;
    clearScreenDown(callback?: () => void): boolean;
  }

  const tty: {
    readonly isatty: typeof isatty;
    readonly ReadStream: typeof ReadStream;
    readonly WriteStream: typeof WriteStream;
  };
  export default tty;
}

declare module "tty" {
  export * from "node:tty";
  export { default } from "node:tty";
}
