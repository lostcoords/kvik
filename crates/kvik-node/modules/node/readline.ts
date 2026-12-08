/**
 * The code of `node:readline`: `createInterface` and the `Interface` of callbacks, the cursor helpers, and
 * `emitKeypressEvents`, as `lib/readline.js` of Node 26 has them. `promises` is `node:readline/promises`.
 */

import { abortError } from "kvik:internal/node/errors";
import {
  Interface as BaseInterface,
  type Completer,
  clearLine,
  clearScreenDown,
  cursorTo,
  emitKeypressEvents,
  type InterfaceOptions,
  moveCursor,
} from "kvik:internal/node/readline_interface";
import type { Key } from "kvik:internal/node/readline_utils";
import { inspect } from "kvik:internal/web/format";
import promises from "node:readline/promises";
import type { Readable, Writable } from "node:stream";

export type { Completer, InterfaceOptions as ReadLineOptions, Key };

/** A completer of one argument, made into one of a callback, as Node takes both. */
function callbackCompleter(completer: unknown): unknown {
  if (typeof completer !== "function" || completer.length === 2) return completer;
  return (line: string, callback: (error: unknown, value: unknown) => void) => callback(null, completer(line));
}

type QuestionOptions = { signal?: AbortSignal };

/** The `Interface` of `node:readline`: `question` gives the answer to a callback, and so does the completer. */
class CallbackInterface extends BaseInterface {
  constructor(input: Readable | InterfaceOptions, output?: Writable | null, completer?: Completer, terminal?: boolean) {
    if ((input as InterfaceOptions)?.input) {
      const options = { ...(input as InterfaceOptions) };
      options.completer = callbackCompleter(options.completer) as Completer;
      super(options);
    } else {
      super(input, output, callbackCompleter(completer) as Completer, terminal);
    }
    const process = (globalThis as unknown as { process: { env: Record<string, string | undefined> } }).process;
    if (this.terminal && process.env.TERM === "dumb") this._ttyWrite = ttyWriteDumb;
  }

  /** Write `query`, and give the next line to `callback`, unless `options.signal` aborts first. */
  question(
    query: string,
    options?: QuestionOptions | ((answer: string) => void),
    callback?: (answer: string) => void,
  ): void {
    const answered = typeof options === "function" ? options : callback;
    const settings: QuestionOptions = options === null || typeof options !== "object" ? {} : options;
    let done = answered;
    const signal = settings.signal;
    if (signal) {
      if (signal.aborted) return;
      const onAbort = () => this._questionCancel();
      signal.addEventListener("abort", onAbort, { once: true });
      done = (answer: string) => {
        signal.removeEventListener("abort", onAbort);
        return answered?.(answer);
      };
    }
    if (typeof done === "function") this._question(query, done);
  }

  /** Complete with the completer of a callback, as the `Interface` of Node does. */
  override async _tabComplete(lastKeypressWasTab: boolean): Promise<void> {
    this.pause();
    const text = this.line.slice(0, this.cursor);
    (this.completer as Completer)(text, (error, value) => {
      this.resume();
      if (error) {
        this._writeToOutput(`Tab completion error: ${inspect(error)}`);
        return;
      }
      this._tabCompleter(lastKeypressWasTab, value);
    });
  }
}

/** The promise form of `question` for `util.promisify`, as Node gives it. */
Object.defineProperty(CallbackInterface.prototype.question, Symbol.for("nodejs.util.promisify.custom"), {
  value: function question(this: CallbackInterface, query: string, options?: QuestionOptions): Promise<string> {
    const settings: QuestionOptions = options === null || typeof options !== "object" ? {} : options;
    const signal = settings.signal;
    if (signal?.aborted) return Promise.reject(abortError(signal));
    return new Promise((resolve, reject) => {
      let done: (answer: string) => void = resolve;
      if (signal) {
        const onAbort = () => reject(abortError(signal));
        signal.addEventListener("abort", onAbort, { once: true });
        done = (answer: string) => {
          signal.removeEventListener("abort", onAbort);
          resolve(answer);
        };
      }
      this.question(query, settings, done);
    });
  },
});

/** The editor of a `dumb` terminal: no cursor moves, only the line and its end. */
function ttyWriteDumb(this: CallbackInterface, s: string | undefined, key?: Partial<Key>): void {
  const pressed = key || {};
  if (pressed.name === "escape") return;
  if (this._sawReturnAt && pressed.name !== "enter") this._sawReturnAt = 0;
  if (pressed.ctrl) {
    if (pressed.name === "c") {
      if (this.listenerCount("SIGINT") > 0) this.emit("SIGINT");
      else this.close();
      return;
    }
    if (pressed.name === "d") {
      this.close();
      return;
    }
  }
  switch (pressed.name) {
    case "return":
      this._sawReturnAt = Date.now();
      this._line();
      break;
    case "enter":
      if (this._sawReturnAt === 0 || Date.now() - this._sawReturnAt > this.crlfDelay) this._line();
      this._sawReturnAt = 0;
      break;
    default:
      if (typeof s === "string" && s) {
        this.line += s;
        this.cursor += s.length;
        this._writeToOutput(s);
      }
  }
}

export type Interface = CallbackInterface;

/** The `Interface` of Node, which a call without `new` makes too. */
export const Interface = function Interface(
  this: unknown,
  input: Readable | InterfaceOptions,
  output?: Writable | null,
  completer?: Completer,
  terminal?: boolean,
) {
  return Reflect.construct(CallbackInterface, [input, output, completer, terminal], new.target ?? Interface);
} as unknown as {
  new (
    input: Readable | InterfaceOptions,
    output?: Writable | null,
    completer?: Completer,
    terminal?: boolean,
  ): CallbackInterface;
  (
    input: Readable | InterfaceOptions,
    output?: Writable | null,
    completer?: Completer,
    terminal?: boolean,
  ): CallbackInterface;
  prototype: CallbackInterface;
};
Interface.prototype = CallbackInterface.prototype;
Object.defineProperty(CallbackInterface.prototype, "constructor", {
  value: Interface,
  writable: true,
  configurable: true,
});
Object.setPrototypeOf(Interface, BaseInterface);

/** A new `Interface`, as `readline.createInterface` of Node. */
export function createInterface(
  input: Readable | InterfaceOptions,
  output?: Writable | null,
  completer?: Completer,
  terminal?: boolean,
): CallbackInterface {
  return new CallbackInterface(input, output, completer, terminal);
}

export { clearLine, clearScreenDown, cursorTo, emitKeypressEvents, moveCursor, promises };

const readline = {
  Interface,
  clearLine,
  clearScreenDown,
  createInterface,
  cursorTo,
  emitKeypressEvents,
  moveCursor,
  promises,
};

export default readline;
