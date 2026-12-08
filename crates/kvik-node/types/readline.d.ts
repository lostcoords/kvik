/** The line reader of Node: `node:readline` and `node:readline/promises`, with the line editor of a terminal. */
declare module "node:readline" {
  import type { EventEmitter } from "node:events";
  import type * as Promises from "node:readline/promises";
  import type { Readable, Writable } from "node:stream";

  /** A key of a terminal, as the `keypress` event gives it. */
  export interface Key {
    sequence: string | null;
    name: string | undefined;
    ctrl: boolean;
    meta: boolean;
    shift: boolean;
    code?: string;
  }

  /** The completions of a line, and the part of it that they complete. */
  export type CompleterResult = [string[], string];
  export type Completer =
    | ((line: string) => CompleterResult)
    | ((line: string, callback: (error: unknown, result: CompleterResult) => void) => void);

  export interface ReadLineOptions {
    input: Readable;
    output?: Writable | null;
    completer?: Completer;
    terminal?: boolean;
    history?: string[];
    historySize?: number;
    removeHistoryDuplicates?: boolean;
    prompt?: string;
    crlfDelay?: number;
    escapeCodeTimeout?: number;
    tabSize?: number;
    signal?: AbortSignal;
  }

  /** A line reader: `line` for each line of the input, and `close` at its end. */
  export class Interface extends EventEmitter {
    constructor(input: Readable | ReadLineOptions, output?: Writable | null, completer?: Completer, terminal?: boolean);
    readonly terminal: boolean;
    readonly line: string;
    readonly cursor: number;
    readonly closed: boolean;
    readonly input: Readable;
    readonly output: Writable | null | undefined;
    history: string[];
    getPrompt(): string;
    setPrompt(prompt: string): void;
    prompt(preserveCursor?: boolean): void;
    question(query: string, callback: (answer: string) => void): void;
    question(query: string, options: { signal?: AbortSignal }, callback: (answer: string) => void): void;
    pause(): this | undefined;
    resume(): this | undefined;
    close(): void;
    write(data: string | Buffer, key?: Partial<Key>): void;
    getCursorPos(): { rows: number; cols: number };
    [Symbol.asyncIterator](): AsyncIterableIterator<string>;
    [Symbol.dispose](): void;
  }

  export function createInterface(
    input: Readable | ReadLineOptions,
    output?: Writable | null,
    completer?: Completer,
    terminal?: boolean,
  ): Interface;
  export function clearLine(stream: Writable | null | undefined, dir: -1 | 0 | 1, callback?: () => void): boolean;
  export function clearScreenDown(stream: Writable | null | undefined, callback?: () => void): boolean;
  export function cursorTo(
    stream: Writable | null | undefined,
    x: number,
    y?: number | (() => void),
    callback?: () => void,
  ): boolean;
  export function moveCursor(
    stream: Writable | null | undefined,
    dx: number,
    dy: number,
    callback?: () => void,
  ): boolean;
  export function emitKeypressEvents(stream: Readable, readlineInterface?: Interface): void;
  export const promises: typeof Promises.default;

  const readline: {
    readonly Interface: typeof Interface;
    readonly clearLine: typeof clearLine;
    readonly clearScreenDown: typeof clearScreenDown;
    readonly createInterface: typeof createInterface;
    readonly cursorTo: typeof cursorTo;
    readonly emitKeypressEvents: typeof emitKeypressEvents;
    readonly moveCursor: typeof moveCursor;
    readonly promises: typeof promises;
  };
  export default readline;
}

declare module "node:readline/promises" {
  import type { EventEmitter } from "node:events";
  import type { Completer, Key, ReadLineOptions } from "node:readline";
  import type { Readable, Writable } from "node:stream";

  /** A line reader whose `question` gives a promise. */
  export class Interface extends EventEmitter {
    constructor(input: Readable | ReadLineOptions, output?: Writable | null, completer?: Completer, terminal?: boolean);
    readonly terminal: boolean;
    readonly line: string;
    readonly cursor: number;
    readonly closed: boolean;
    readonly input: Readable;
    readonly output: Writable | null | undefined;
    history: string[];
    getPrompt(): string;
    setPrompt(prompt: string): void;
    prompt(preserveCursor?: boolean): void;
    question(query: string, options?: { signal?: AbortSignal }): Promise<string>;
    pause(): this | undefined;
    resume(): this | undefined;
    close(): void;
    write(data: string | Buffer, key?: Partial<Key>): void;
    getCursorPos(): { rows: number; cols: number };
    [Symbol.asyncIterator](): AsyncIterableIterator<string>;
    [Symbol.dispose](): void;
  }

  /** Moves of the cursor of a stream, gathered until `commit`. */
  export class Readline {
    constructor(stream: Writable, options?: { autoCommit?: boolean });
    cursorTo(x: number, y?: number): this;
    moveCursor(dx: number, dy: number): this;
    clearLine(dir: -1 | 0 | 1): this;
    clearScreenDown(): this;
    commit(): Promise<void>;
    rollback(): this;
  }

  export function createInterface(
    input: Readable | ReadLineOptions,
    output?: Writable | null,
    completer?: Completer,
    terminal?: boolean,
  ): Interface;

  const promises: {
    readonly Interface: typeof Interface;
    readonly Readline: typeof Readline;
    readonly createInterface: typeof createInterface;
  };
  export default promises;
}
