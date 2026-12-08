/**
 * The code of `node:readline/promises`: `createInterface`, the `Interface` whose `question` gives a promise, and
 * `Readline`, which gathers moves of the cursor until `commit`, as Node 26 has them. Its declaration is
 * `types/readline.d.ts`.
 */

import { nextTick } from "kvik:internal/native";
import { abortError, invalidArgType } from "kvik:internal/node/errors";
import {
  Interface as BaseInterface,
  type Completer,
  type InterfaceOptions,
} from "kvik:internal/node/readline_interface";
import {
  CLEAR_LINE,
  CLEAR_SCREEN_DOWN,
  CLEAR_TO_LINE_BEGINNING,
  CLEAR_TO_LINE_END,
  csi,
} from "kvik:internal/node/readline_utils";
import { validateInteger } from "kvik:internal/node/validators";
import type { ReadLineOptions, Completer as ReadlineCompleter } from "node:readline";
import type * as Declared from "node:readline/promises";
import type { Readable, Writable } from "node:stream";

/** The `Interface` of `node:readline/promises`: `question` gives a promise of the answer. */
export class Interface extends BaseInterface {
  /** Write `query`, and give the next line, or reject with `AbortError` when `options.signal` aborts. */
  question(query: string, options: { signal?: AbortSignal } = {}): Promise<string> {
    return new Promise((resolve, reject) => {
      let done: (answer: string) => void = resolve;
      const signal = options?.signal;
      if (signal) {
        if (signal === null || typeof signal !== "object" || !("aborted" in signal)) {
          throw invalidArgType("options.signal", "an instance of AbortSignal", signal);
        }
        if (signal.aborted) {
          reject(abortError(signal));
          return;
        }
        const onAbort = () => {
          this._questionCancel();
          reject(abortError(signal));
        };
        signal.addEventListener("abort", onAbort, { once: true });
        done = (answer: string) => {
          signal.removeEventListener("abort", onAbort);
          resolve(answer);
        };
      }
      this._questionReject = reject;
      this._question(query, done);
    });
  }
}

/** A new `Interface`, as `readlinePromises.createInterface` of Node. */
export function createInterface(
  input: Readable | ReadLineOptions,
  output?: Writable | null,
  completer?: ReadlineCompleter,
  terminal?: boolean,
): Interface {
  return new Interface(input as Readable | InterfaceOptions, output, completer as Completer, terminal);
}

/** Moves of the cursor of `stream`, gathered until `commit`, or written at once with `autoCommit`. */
export class Readline {
  readonly #stream: Writable;
  readonly #autoCommit: boolean = false;
  #todo: string[] = [];

  constructor(stream: Writable, options?: { autoCommit?: boolean }) {
    if (stream === null || typeof stream !== "object" || typeof (stream as Writable).write !== "function") {
      throw invalidArgType("stream", "an instance of Writable", stream);
    }
    this.#stream = stream;
    if (options?.autoCommit != null) {
      if (typeof options.autoCommit !== "boolean") {
        throw invalidArgType("options.autoCommit", "of type boolean", options.autoCommit);
      }
      this.#autoCommit = options.autoCommit;
    }
  }

  #add(data: string): this {
    if (this.#autoCommit) nextTick(() => this.#stream.write(data));
    else this.#todo.push(data);
    return this;
  }

  cursorTo(x: number, y?: number): this {
    validateInteger(x, "x");
    if (y != null) validateInteger(y, "y");
    return this.#add(y == null ? csi(`${x + 1}G`) : csi(`${y + 1};${x + 1}H`));
  }

  moveCursor(dx: number, dy: number): this {
    if (!(dx || dy)) return this;
    validateInteger(dx, "dx");
    validateInteger(dy, "dy");
    let data = "";
    if (dx < 0) data += csi(`${-dx}D`);
    else if (dx > 0) data += csi(`${dx}C`);
    if (dy < 0) data += csi(`${-dy}A`);
    else if (dy > 0) data += csi(`${dy}B`);
    return this.#add(data);
  }

  clearLine(dir: -1 | 0 | 1): this {
    validateInteger(dir, "dir", -1, 1);
    return this.#add(dir < 0 ? CLEAR_TO_LINE_BEGINNING : dir > 0 ? CLEAR_TO_LINE_END : CLEAR_LINE);
  }

  clearScreenDown(): this {
    return this.#add(CLEAR_SCREEN_DOWN);
  }

  /** Write the gathered moves, and resolve when they are written. */
  commit(): Promise<void> {
    return new Promise((resolve) => {
      this.#stream.write(this.#todo.join(""), resolve as () => void);
      this.#todo = [];
    });
  }

  rollback(): this {
    this.#todo = [];
    return this;
  }
}

const promises: typeof Declared.default = {
  Interface,
  Readline,
  createInterface,
} as unknown as typeof Declared.default;
export default promises;
