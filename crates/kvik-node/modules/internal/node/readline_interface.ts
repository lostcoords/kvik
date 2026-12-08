/**
 * The `Interface` of `node:readline` and `node:readline/promises`, a port of `lib/internal/readline/interface.js` of
 * Node 26, with the line editor of a terminal, its history, its kill ring, and its undo stack; and the cursor helpers
 * and `emitKeypressEvents` of `lib/internal/readline/callbacks.js` and `emitKeypressEvents.js`. As in the public
 * `Interface` of Node, the steps are the methods `_ttyWrite`, `_refreshLine`, `_writeToOutput`, and the others, so a
 * program that replaces one changes what the editor does.
 */

import { nextTick } from "kvik:internal/native";
import { abortError, coded, invalidArgType, invalidArgValue } from "kvik:internal/node/errors";
import {
  CLEAR_LINE,
  CLEAR_SCREEN_DOWN,
  CLEAR_TO_LINE_BEGINNING,
  CLEAR_TO_LINE_END,
  charLengthAt,
  charLengthLeft,
  commonPrefix,
  csi,
  ESCAPE,
  emitKeys,
  type Key,
  stripVTControl,
} from "kvik:internal/node/readline_utils";
import { validateFunction, validateInteger, validateNumber, validateString } from "kvik:internal/node/validators";
import { inspect, inspectorModule } from "kvik:internal/web/format";
import { EventEmitter, on } from "node:events";
import type { Readable, Writable } from "node:stream";
import { StringDecoder } from "node:string_decoder";

const MAX_UNDO_REDO_STACK_SIZE = 2048;
const MIN_CRLF_DELAY = 100;
const ESCAPE_CODE_TIMEOUT = 500;
const MAX_LENGTH_OF_KILL_RING = 32;
const MULTILINE_PROMPT = "| ";
const HISTORY_SIZE = 30;

/** The end of a line: `\r\n`, `\n`, `\r` not before `\n`, and the separators of lines and paragraphs of Unicode. */
const LINE_ENDING = /\r?\n|\r(?!\n)|\u2028|\u2029/g;

/** The process of Node, read when a step needs it. */
const processGlobal = () =>
  (
    globalThis as unknown as {
      process: {
        env: Record<string, string | undefined>;
        platform: string;
        pid: number;
        kill: (pid: number, signal: string) => void;
        once: (name: string, listener: () => void) => void;
      };
    }
  ).process;

/** A stream that the cursor helpers write to. */
type Output = Pick<Writable, "write"> | null | undefined;
type Callback = (error?: Error | null) => void;

/** Move the cursor to column `x`, and to row `y` when it is given, as `readline.cursorTo` of Node. */
export function cursorTo(stream: Output, x: unknown, y?: unknown, callback?: unknown): boolean {
  if (callback !== undefined) validateFunction(callback, "callback");
  if (typeof y === "function") {
    callback = y;
    y = undefined;
  }
  if (Number.isNaN(x)) throw invalidArgValue("x", x);
  if (Number.isNaN(y)) throw invalidArgValue("y", y);
  if (stream == null || (typeof x !== "number" && typeof y !== "number")) {
    if (typeof callback === "function") nextTick(callback as Callback, null);
    return true;
  }
  if (typeof x !== "number")
    throw coded(TypeError, "ERR_INVALID_CURSOR_POS", "Cannot set cursor row without setting its column");
  const data = typeof y !== "number" ? csi(`${x + 1}G`) : csi(`${y + 1};${x + 1}H`);
  return stream.write(data, callback as Callback);
}

/** Move the cursor `dx` columns and `dy` rows, as `readline.moveCursor` of Node. */
export function moveCursor(stream: Output, dx: number, dy: number, callback?: unknown): boolean {
  if (callback !== undefined) validateFunction(callback, "callback");
  if (stream == null || !(dx || dy)) {
    if (typeof callback === "function") nextTick(callback as Callback, null);
    return true;
  }
  let data = "";
  if (dx < 0) data += csi(`${-dx}D`);
  else if (dx > 0) data += csi(`${dx}C`);
  if (dy < 0) data += csi(`${-dy}A`);
  else if (dy > 0) data += csi(`${dy}B`);
  return stream.write(data, callback as Callback);
}

/** Clear the line of the cursor: before it for a negative `dir`, after it for a positive one, else all of it. */
export function clearLine(stream: Output, dir: number, callback?: unknown): boolean {
  if (callback !== undefined) validateFunction(callback, "callback");
  if (stream == null) {
    if (typeof callback === "function") nextTick(callback as Callback, null);
    return true;
  }
  const type = dir < 0 ? CLEAR_TO_LINE_BEGINNING : dir > 0 ? CLEAR_TO_LINE_END : CLEAR_LINE;
  return stream.write(type, callback as Callback);
}

/** Clear the screen from the cursor down, as `readline.clearScreenDown` of Node. */
export function clearScreenDown(stream: Output, callback?: unknown): boolean {
  if (callback !== undefined) validateFunction(callback, "callback");
  if (stream == null) {
    if (typeof callback === "function") nextTick(callback as Callback, null);
    return true;
  }
  return stream.write(CLEAR_SCREEN_DOWN, callback as Callback);
}

const KEYPRESS_DECODER = Symbol("keypress-decoder");
const ESCAPE_DECODER = Symbol("escape-decoder");

/** The input stream of a terminal, with the decoders of `emitKeypressEvents`. */
type KeyStream = Readable & {
  [KEYPRESS_DECODER]?: StringDecoder;
  [ESCAPE_DECODER]?: Generator<void, never, string>;
};

/**
 * Make `stream` emit a `keypress` event for each key of its data while it has a listener of `keypress`, as
 * `readline.emitKeypressEvents` of Node.
 */
export function emitKeypressEvents(stream: Readable, readlineInterface: object = {}): void {
  const iface = readlineInterface as {
    escapeCodeTimeout?: number;
    _sawKeyPress?: boolean;
    isCompletionEnabled?: boolean;
  };
  const input = stream as KeyStream;
  if (input[KEYPRESS_DECODER]) return;
  input[KEYPRESS_DECODER] = new StringDecoder("utf8");
  input[ESCAPE_DECODER] = emitKeys(input);
  input[ESCAPE_DECODER].next();
  const triggerEscape = () => input[ESCAPE_DECODER]?.next("");
  const escapeCodeTimeout = iface.escapeCodeTimeout ?? ESCAPE_CODE_TIMEOUT;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const onData = (data: Uint8Array) => {
    if (input.listenerCount("keypress") > 0) {
      const text = input[KEYPRESS_DECODER]?.write(data) ?? "";
      if (!text) return;
      clearTimeout(timer);
      iface._sawKeyPress = charLengthAt(text, 0) === text.length;
      iface.isCompletionEnabled = false;
      let length = 0;
      for (const character of text) {
        length += character.length;
        if (length === text.length) iface.isCompletionEnabled = true;
        try {
          input[ESCAPE_DECODER]?.next(character);
          if (length === text.length && character === ESCAPE) timer = setTimeout(triggerEscape, escapeCodeTimeout);
        } catch (error) {
          input[ESCAPE_DECODER] = emitKeys(input);
          input[ESCAPE_DECODER].next();
          throw error;
        }
      }
    } else {
      input.removeListener("data", onData);
      input.on("newListener", onNewListener);
    }
  };
  const onNewListener = (event: string | symbol) => {
    if (event === "keypress") {
      input.on("data", onData);
      input.removeListener("newListener", onNewListener);
    }
  };
  if (input.listenerCount("keypress") > 0) input.on("data", onData);
  else input.on("newListener", onNewListener);
}

/** `line` with its `from` separators turned into `to` and its parts in the reverse order, as `reverseString` of Node. */
function reverseString(line: string, from = "\r", to = "\r"): string {
  const parts = line.split(from);
  let result = "";
  for (let index = parts.length - 1; index > 0; index--) result += parts[index] + to;
  return result + parts[0];
}

/** The history of an `Interface`, newest first, as the part of `ReplHistory` of Node that readline uses. */
class History {
  history: string[];
  index = -1;
  readonly size: number;
  readonly #removeDuplicates: boolean;
  readonly #context: Interface;

  constructor(context: Interface, options: { history?: unknown; size?: unknown; removeHistoryDuplicates?: unknown }) {
    if (options.history !== undefined && !Array.isArray(options.history)) {
      throw invalidArgType("history", "an instance of Array", options.history);
    }
    if (options.size !== undefined) validateNumber(options.size, "size", 0);
    this.#context = context;
    this.#removeDuplicates = !!options.removeHistoryDuplicates;
    this.size = (options.size as number | undefined) ?? HISTORY_SIZE;
    this.history = (options.history as string[] | undefined) ?? [];
  }

  addHistory(isMultiline: boolean, lastCommandErrored: boolean): string {
    const line = this.#context.line;
    if (line.length === 0) return "";
    if (this.size === 0) return line;
    if (line.trim().length === 0) return line;
    if ((isMultiline && this.index === -1) || lastCommandErrored) this.history.shift();
    const normalized = reverseString(line, "\n", "\r");
    if (this.history.length === 0 || this.history[0] !== normalized) {
      if (this.#removeDuplicates) {
        const duplicate = this.history.indexOf(normalized);
        if (duplicate !== -1) this.history.splice(duplicate, 1);
      }
      this.history.unshift(normalized);
      if (this.history.length > this.size) this.history.pop();
    }
    this.index = -1;
    const final = isMultiline ? reverseString(this.history[0] as string) : (this.history[0] as string);
    this.#context.emit("history", this.history);
    return final;
  }

  canNavigateToNext(): boolean {
    return this.index > -1 && this.history.length > 0;
  }

  navigateToNext(search: string | null): string | null {
    if (!this.canNavigateToNext()) return null;
    const prefix = search || "";
    let index = this.index - 1;
    while (
      index >= 0 &&
      (!(this.history[index] as string).startsWith(prefix) || this.#context.line === this.history[index])
    ) {
      index--;
    }
    this.index = index;
    return index === -1 ? prefix : reverseString(this.history[index] as string, "\r", "\n");
  }

  canNavigateToPrevious(): boolean {
    return this.history.length !== this.index && this.history.length > 0;
  }

  navigateToPrevious(search: string | null): string | null {
    if (!this.canNavigateToPrevious()) return null;
    const prefix = search || "";
    let index = this.index + 1;
    while (
      index < this.history.length &&
      (!(this.history[index] as string).startsWith(prefix) || this.#context.line === this.history[index])
    ) {
      index++;
    }
    this.index = index;
    return index === this.history.length ? prefix : reverseString(this.history[index] as string, "\r", "\n");
  }
}

/** A completer: the completions of a line and the part of it that they complete. */
export type Completer = (line: string, callback?: (error: unknown, value: [string[], string]) => void) => unknown;

/** The options of an `Interface`. */
export interface InterfaceOptions {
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

/** The input of an `Interface`, with the raw mode of a terminal when it has one. */
type Input = Readable & { isRaw?: boolean; setRawMode?: (mode: boolean) => unknown };
/** The output of an `Interface`, with the columns of a terminal when it has them. */
type InterfaceOutput = Writable & { columns?: number; isTTY?: boolean };

/** The base of the `Interface` of `node:readline` and `node:readline/promises`. */
export class Interface extends EventEmitter {
  terminal: boolean;
  line = "";
  cursor!: number;
  input: Input;
  output: InterfaceOutput | null | undefined;
  completer: Completer | undefined;
  crlfDelay: number;
  escapeCodeTimeout = ESCAPE_CODE_TIMEOUT;
  tabSize = 8;
  isCompletionEnabled = true;
  closed!: boolean;
  paused!: boolean;
  prevRows!: number;
  historyManager!: History;
  _sawReturnAt = 0;
  _sawKeyPress = false;
  _previousKey: Partial<Key> | null = null;
  _prompt = "> ";
  _oldPrompt = "";
  _questionCallback: ((answer: string) => void) | null = null;
  _questionReject: ((reason: Error) => void) | undefined;
  _decoder: StringDecoder | undefined;
  _line_buffer: string | undefined;
  #isMultiline = false;
  #substringSearch: string | null = null;
  #undoStack: { text: string; cursor: number }[] = [];
  #redoStack: { text: string; cursor: number }[] = [];
  #previousCursorCols = -1;
  readonly #killRing: string[] = [];
  #killRingCursor = 0;
  #yanking = false;
  #lines: AsyncIterableIterator<string> | undefined;

  constructor(input: Readable | InterfaceOptions, output?: Writable | null, completer?: Completer, terminal?: boolean) {
    super();
    let crlfDelay: number | undefined;
    let prompt = "> ";
    let signal: AbortSignal | undefined;
    let historyOptions: ConstructorParameters<typeof History>[1] = {};
    const options = input as InterfaceOptions;
    if (options?.input) {
      output = options.output;
      completer = options.completer;
      terminal = options.terminal;
      signal = options.signal;
      if (options.tabSize !== undefined) {
        validateInteger(options.tabSize, "tabSize", 1, 4_294_967_295);
        this.tabSize = options.tabSize;
      }
      if (options.prompt !== undefined) prompt = options.prompt;
      if (options.escapeCodeTimeout !== undefined) {
        if (!Number.isFinite(options.escapeCodeTimeout)) {
          throw invalidArgValue("input.escapeCodeTimeout", this.escapeCodeTimeout);
        }
        this.escapeCodeTimeout = options.escapeCodeTimeout;
      }
      if (signal !== undefined && (signal === null || typeof signal !== "object" || !("aborted" in signal))) {
        throw invalidArgType("options.signal", "an instance of AbortSignal", signal);
      }
      crlfDelay = options.crlfDelay;
      historyOptions = {
        size: options.historySize,
        history: options.history,
        removeHistoryDuplicates: options.removeHistoryDuplicates,
      };
      input = options.input;
    }
    this.historyManager = new History(this, historyOptions);
    if (completer !== undefined && typeof completer !== "function") throw invalidArgValue("completer", completer);
    if (terminal === undefined && output != null) terminal = !!(output as InterfaceOutput).isTTY;
    this.output = output as InterfaceOutput | null | undefined;
    this.input = input as Input;
    this.crlfDelay = crlfDelay ? Math.max(MIN_CRLF_DELAY, crlfDelay) : MIN_CRLF_DELAY;
    this.completer = completer;
    this.setPrompt(prompt);
    this.terminal = !!terminal;
    this.#listen(this.input, this.output);
    if (signal) {
      const onAborted = () => this.close();
      if (signal.aborted) nextTick(onAborted);
      else {
        signal.addEventListener("abort", onAborted, { once: true });
        this.once("close", () => signal.removeEventListener("abort", onAborted));
      }
    }
    this.#setLine("");
    this.input.resume();
  }

  /** Listen to `input`: its lines, or its keys on a terminal. */
  #listen(input: Input, output: InterfaceOutput | null | undefined): void {
    const onerror = (error: Error) => this.emit("error", error);
    input.on("error", onerror);
    if (!this.terminal) {
      const ondata = (data: Uint8Array) => this._normalWrite(data);
      const onend = () => {
        if (typeof this._line_buffer === "string" && this._line_buffer.length > 0) this.emit("line", this._line_buffer);
        this.close();
      };
      input.on("data", ondata);
      input.on("end", onend);
      this.once("close", () => {
        input.removeListener("data", ondata);
        input.removeListener("error", onerror);
        input.removeListener("end", onend);
      });
      this._decoder = new StringDecoder("utf8");
      return;
    }
    const onkeypress = (s: string | undefined, key: Key) => {
      this._ttyWrite(s, key);
      if (key?.sequence) {
        const ch = key.sequence.codePointAt(0) as number;
        if (ch >= 0xd8_00 && ch <= 0xdf_ff) this._refreshLine();
      }
    };
    const ontermend = () => {
      if (typeof this.line === "string" && this.line.length > 0) this.emit("line", this.line);
      this.close();
    };
    const onresize = () => this._refreshLine();
    emitKeypressEvents(input, this);
    input.on("keypress", onkeypress);
    input.on("end", ontermend);
    this._setRawMode(true);
    this.terminal = true;
    this.cursor = 0;
    output?.on("resize", onresize);
    this.once("close", () => {
      input.removeListener("keypress", onkeypress);
      input.removeListener("error", onerror);
      input.removeListener("end", ontermend);
      output?.removeListener("resize", onresize);
    });
  }

  get history(): string[] {
    return this.historyManager.history;
  }

  set history(value: string[]) {
    this.historyManager.history = value;
  }

  get historyIndex(): number {
    return this.historyManager.index;
  }

  set historyIndex(value: number) {
    this.historyManager.index = value;
  }

  get historySize(): number {
    return this.historyManager.size;
  }

  get isFlushing(): boolean {
    return false;
  }

  get columns(): number {
    return this.output?.columns || Number.POSITIVE_INFINITY;
  }

  setPrompt(prompt: string): void {
    this._prompt = prompt;
  }

  getPrompt(): string {
    return this._prompt;
  }

  _setRawMode(mode: boolean): boolean | undefined {
    const wasInRawMode = this.input.isRaw;
    if (typeof this.input.setRawMode === "function") this.input.setRawMode(mode);
    return wasInRawMode;
  }

  /** Write the prompt to a new line of the output. */
  prompt(preserveCursor?: boolean): void {
    if (this.paused) this.resume();
    if (this.terminal && processGlobal().env.TERM !== "dumb") {
      if (!preserveCursor) this.cursor = 0;
      this._refreshLine();
    } else {
      this._writeToOutput(this._prompt);
    }
  }

  /** Write `query` as the prompt, and give the next line to `callback`. */
  _question(query: string, callback: (answer: string) => void): void {
    if (this.closed) throw coded(Error, "ERR_USE_AFTER_CLOSE", "readline was closed");
    if (this._questionCallback) {
      this.prompt();
    } else {
      this._oldPrompt = this._prompt;
      this.setPrompt(query);
      this._questionCallback = callback;
      this.prompt();
    }
  }

  #setLine(line = ""): void {
    this.line = line;
    this.#isMultiline = line.includes("\n");
  }

  _onLine(line: string): void {
    if (this._questionCallback) {
      const callback = this._questionCallback;
      this._questionCallback = null;
      this.setPrompt(this._oldPrompt);
      callback(line);
    } else {
      this.emit("line", line);
    }
  }

  /** Forget the question in progress, as an abort of its signal does. */
  _questionCancel(): void {
    if (this._questionCallback) {
      this._questionCallback = null;
      this.setPrompt(this._oldPrompt);
      this.clearLine();
    }
  }

  _writeToOutput(text: string): void {
    validateString(text, "stringToWrite");
    this.output?.write(text);
  }

  _addHistory(): string {
    return this.historyManager.addHistory(this.#isMultiline, false);
  }

  /** Write the prompt and the line again, with the cursor where it was. */
  _refreshLine(): void {
    const line = this._prompt + this.line;
    const displayed = this._getDisplayPos(line);
    const cursorPos = this.getCursorPos();
    const prevRows = this.prevRows || 0;
    if (prevRows > 0) moveCursor(this.output, 0, -prevRows);
    cursorTo(this.output, 0);
    clearScreenDown(this.output);
    if (this.#isMultiline) {
      const lines = this.line.split("\n");
      this._writeToOutput(this._prompt + lines[0]);
      for (let index = 1; index < lines.length; index++) this._writeToOutput(`\n${MULTILINE_PROMPT}${lines[index]}`);
    } else {
      this._writeToOutput(this._prompt + this.line);
    }
    if (displayed.cols === 0) this._writeToOutput(" ");
    cursorTo(this.output, cursorPos.cols);
    const diff = displayed.rows - cursorPos.rows;
    if (diff > 0) moveCursor(this.output, 0, -diff);
    this.prevRows = cursorPos.rows;
  }

  close(): void {
    if (this.closed) return;
    this.pause();
    if (this.terminal) this._setRawMode(false);
    this.closed = true;
    this.emit("close");
  }

  pause(): this | undefined {
    if (this.closed) throw coded(Error, "ERR_USE_AFTER_CLOSE", "readline was closed");
    if (this.paused) return undefined;
    this.input.pause();
    this.paused = true;
    this.emit("pause");
    return this;
  }

  resume(): this | undefined {
    if (this.closed) throw coded(Error, "ERR_USE_AFTER_CLOSE", "readline was closed");
    if (!this.paused) return undefined;
    this.input.resume();
    this.paused = false;
    this.emit("resume");
    return this;
  }

  /** Write `data` as typed input, with `key` on a terminal. */
  write(data: unknown, key?: Partial<Key>): void {
    if (this.closed) throw coded(Error, "ERR_USE_AFTER_CLOSE", "readline was closed");
    if (this.paused) this.resume();
    if (this.terminal) this._ttyWrite(data as string | undefined, key);
    else this._normalWrite(data as Uint8Array | string | undefined);
  }

  /** Split the data of an input that is no terminal into lines. */
  _normalWrite(data: Uint8Array | string | undefined): void {
    if (data === undefined) return;
    let text = typeof data === "string" ? data : (this._decoder?.write(data) ?? "");
    if (this._sawReturnAt && Date.now() - this._sawReturnAt <= this.crlfDelay) {
      if (text.codePointAt(0) === 10) text = text.slice(1);
      this._sawReturnAt = 0;
    }
    if (!text) return;
    const lines =
      text.includes("\r") || text.includes("\u2028") || text.includes("\u2029")
        ? text.split(LINE_ENDING)
        : text.split("\n");
    const lastIndex = lines.length - 1;
    if (lastIndex === 0) {
      this._line_buffer = this._line_buffer ? this._line_buffer + text : text;
      return;
    }
    this._sawReturnAt = text.endsWith("\r") ? Date.now() : 0;
    let first = lines[0] as string;
    if (this._line_buffer) first = this._line_buffer + first;
    this._line_buffer = lines[lastIndex];
    this._onLine(first);
    for (let index = 1; index < lastIndex; index++) this._onLine(lines[index] as string);
  }

  _insertString(c: string): void {
    this.#pushToUndoStack(this.line, this.cursor);
    if (!this.isCompletionEnabled) {
      if (this.cursor < this.line.length) {
        this.line = this.line.slice(0, this.cursor) + c + this.line.slice(this.cursor);
      } else {
        this.line += c;
      }
      this.cursor += c.length;
      this._writeToOutput(c);
      return;
    }
    if (this.cursor < this.line.length) {
      this.#setLine(this.line.slice(0, this.cursor) + c + this.line.slice(this.cursor));
      this.cursor += c.length;
      this._refreshLine();
    } else {
      const oldPos = this.getCursorPos();
      this.line += c;
      this.cursor += c.length;
      const newPos = this.getCursorPos();
      if (oldPos.rows < newPos.rows) this._refreshLine();
      else this._writeToOutput(c);
    }
  }

  /** Complete the line before the cursor with the completer, as the promises `Interface` of Node does. */
  async _tabComplete(lastKeypressWasTab: boolean): Promise<void> {
    this.pause();
    const text = this.line.slice(0, this.cursor);
    let value: [string[], string];
    try {
      value = (await (this.completer as Completer)(text)) as [string[], string];
    } catch (error) {
      this._writeToOutput(`Tab completion error: ${inspect(error)}`);
      return;
    } finally {
      this.resume();
    }
    this._tabCompleter(lastKeypressWasTab, value);
  }

  /** Apply `completions` of the text `completeOn`, and list them after a second tab. */
  _tabCompleter(lastKeypressWasTab: boolean, value: [string[], string]): void {
    const completions = value[0];
    const completeOn = value[1];
    if (!completions || completions.length === 0) return;
    const prefix = commonPrefix(completions.filter((entry) => entry !== ""));
    if (prefix.startsWith(completeOn) && prefix.length > completeOn.length) {
      this._insertString(prefix.slice(completeOn.length));
      return;
    } else if (!completeOn.startsWith(prefix)) {
      this.#setLine(this.line.slice(0, this.cursor - completeOn.length) + prefix + this.line.slice(this.cursor));
      this.cursor = this.cursor - completeOn.length + prefix.length;
      this._refreshLine();
      return;
    }
    if (!lastKeypressWasTab) return;
    this.#pushToUndoStack(this.line, this.cursor);
    const widths = completions.map((entry) => inspectorModule().displayWidth(entry));
    const width = Math.max(...widths) + 2;
    let maxColumns = Math.floor(this.columns / width) || 1;
    if (maxColumns === Number.POSITIVE_INFINITY) maxColumns = 1;
    let output = "\r\n";
    let lineIndex = 0;
    let whitespace = 0;
    for (const [index, completion] of completions.entries()) {
      if (completion === "" || lineIndex === maxColumns) {
        output += "\r\n";
        lineIndex = 0;
        whitespace = 0;
      } else {
        output += " ".repeat(whitespace);
      }
      if (completion !== "") {
        output += completion;
        whitespace = width - (widths[index] as number);
        lineIndex++;
      } else {
        output += "\r\n";
      }
    }
    if (lineIndex !== 0) output += "\r\n\r\n";
    this._writeToOutput(output);
    this._refreshLine();
  }

  _wordLeft(): void {
    if (this.cursor > 0) {
      const reversed = Array.from(this.line.slice(0, this.cursor)).reverse().join("");
      const match = /^\s*(?:[^\w\s]+|\w+)?/.exec(reversed) as RegExpExecArray;
      this._moveCursor(-match[0].length);
    }
  }

  _wordRight(): void {
    if (this.cursor < this.line.length) {
      const match = /^(?:\s+|[^\w\s]+|\w+)\s*/.exec(this.line.slice(this.cursor)) as RegExpExecArray;
      this._moveCursor(match[0].length);
    }
  }

  _deleteLeft(): void {
    if (this.cursor > 0 && this.line.length > 0) {
      this.#pushToUndoStack(this.line, this.cursor);
      const size = charLengthLeft(this.line, this.cursor);
      this.line = this.line.slice(0, this.cursor - size) + this.line.slice(this.cursor);
      this.cursor -= size;
      this._refreshLine();
    }
  }

  _deleteRight(): void {
    if (this.cursor < this.line.length) {
      this.#pushToUndoStack(this.line, this.cursor);
      const size = charLengthAt(this.line, this.cursor);
      this.line = this.line.slice(0, this.cursor) + this.line.slice(this.cursor + size);
      this._refreshLine();
    }
  }

  _deleteWordLeft(): void {
    if (this.cursor > 0) {
      this.#pushToUndoStack(this.line, this.cursor);
      let leading = this.line.slice(0, this.cursor);
      const reversed = Array.from(leading).reverse().join("");
      const match = /^\s*(?:[^\w\s]+|\w+)?/.exec(reversed) as RegExpExecArray;
      leading = leading.slice(0, leading.length - match[0].length);
      this.line = leading + this.line.slice(this.cursor);
      this.cursor = leading.length;
      this._refreshLine();
    }
  }

  _deleteWordRight(): void {
    if (this.cursor < this.line.length) {
      this.#pushToUndoStack(this.line, this.cursor);
      const trailing = this.line.slice(this.cursor);
      const match = /^(?:\s+|\W+|\w+)\s*/.exec(trailing) as RegExpExecArray;
      this.line = this.line.slice(0, this.cursor) + trailing.slice(match[0].length);
      this._refreshLine();
    }
  }

  _deleteLineLeft(): void {
    this.#pushToUndoStack(this.line, this.cursor);
    const deleted = this.line.slice(0, this.cursor);
    this.#setLine(this.line.slice(this.cursor));
    this.cursor = 0;
    this.#pushToKillRing(deleted);
    this._refreshLine();
  }

  _deleteLineRight(): void {
    this.#pushToUndoStack(this.line, this.cursor);
    const deleted = this.line.slice(this.cursor);
    this.#setLine(this.line.slice(0, this.cursor));
    this.#pushToKillRing(deleted);
    this._refreshLine();
  }

  #pushToKillRing(deleted: string): void {
    if (!deleted || deleted === this.#killRing[0]) return;
    this.#killRing.unshift(deleted);
    this.#killRingCursor = 0;
    while (this.#killRing.length > MAX_LENGTH_OF_KILL_RING) this.#killRing.pop();
  }

  #yank(): void {
    if (this.#killRing.length > 0) {
      this.#yanking = true;
      this._insertString(this.#killRing[this.#killRingCursor] as string);
    }
  }

  #yankPop(): void {
    if (!this.#yanking || this.#killRing.length <= 1) return;
    const lastYank = this.#killRing[this.#killRingCursor] as string;
    this.#killRingCursor++;
    if (this.#killRingCursor >= this.#killRing.length) this.#killRingCursor = 0;
    const currentYank = this.#killRing[this.#killRingCursor] as string;
    const head = this.line.slice(0, this.cursor - lastYank.length);
    const tail = this.line.slice(this.cursor);
    this.#setLine(head + currentYank + tail);
    this.cursor = head.length + currentYank.length;
    this._refreshLine();
  }

  /** Clear the line: move to its end, write a new line, and start an empty one. */
  clearLine(): void {
    this._moveCursor(Number.POSITIVE_INFINITY);
    this._writeToOutput("\r\n");
    this.#setLine("");
    this.cursor = 0;
    this.prevRows = 0;
  }

  /** End the line: add it to the history, clear it, and give it out. */
  _line(): void {
    const line = this._addHistory();
    this.#undoStack = [];
    this.#redoStack = [];
    this.clearLine();
    this._onLine(line);
  }

  #pushToUndoStack(text: string, cursor: number): void {
    if (this.#undoStack.push({ text, cursor }) > MAX_UNDO_REDO_STACK_SIZE) this.#undoStack.shift();
  }

  #undo(): void {
    const entry = this.#undoStack.pop();
    if (entry === undefined) return;
    this.#redoStack.push({ text: this.line, cursor: this.cursor });
    this.#setLine(entry.text);
    this.cursor = entry.cursor;
    this._refreshLine();
  }

  #redo(): void {
    const entry = this.#redoStack.pop();
    if (entry === undefined) return;
    this.#undoStack.push({ text: this.line, cursor: this.cursor });
    this.#setLine(entry.text);
    this.cursor = entry.cursor;
    this._refreshLine();
  }

  /** Move the cursor one line of a multi-line entry up or down, at its column or the nearest one. */
  #multilineMove(direction: 1 | -1, splitLines: string[], position: { rows: number; cols: number }): void {
    const { rows, cols } = position;
    const current = splitLines[rows] as string;
    const down = direction === 1;
    const adjacent = splitLines[rows + direction] as string;
    let amountToMove: number;
    const clamp = down ? current.length - cols + MULTILINE_PROMPT.length + adjacent.length + 1 : -cols + 1;
    if (cols > adjacent.length + 1) {
      if (this.#previousCursorCols === -1) this.#previousCursorCols = cols;
      amountToMove = clamp;
    } else {
      amountToMove = down ? current.length + 1 : -adjacent.length - 1;
      if (this.#previousCursorCols !== -1) {
        if (this.#previousCursorCols <= adjacent.length) {
          amountToMove += this.#previousCursorCols - cols;
          this.#previousCursorCols = -1;
        } else {
          amountToMove = clamp;
        }
      }
    }
    this._moveCursor(amountToMove);
  }

  _historyNext(): void {
    if (!this.historyManager.canNavigateToNext()) return;
    this.#pushToUndoStack(this.line, this.cursor);
    this.#setLine(this.historyManager.navigateToNext(this.#substringSearch) ?? "");
    this.cursor = this.line.length;
    this._refreshLine();
  }

  _historyPrev(): void {
    if (!this.historyManager.canNavigateToPrevious()) return;
    this.#pushToUndoStack(this.line, this.cursor);
    this.#setLine(this.historyManager.navigateToPrevious(this.#substringSearch) ?? "");
    this.cursor = this.line.length;
    this._refreshLine();
  }

  /** The rows and the column where `text` ends on the output, with wide characters and tabs. */
  _getDisplayPos(text: string): { cols: number; rows: number } {
    let offset = 0;
    const columns = this.columns;
    let rows = 0;
    const { displayWidth } = inspectorModule();
    for (const char of stripVTControl(text)) {
      if (char === "\n") {
        rows += Math.ceil(offset / columns) || 1;
        offset = this.#isMultiline ? MULTILINE_PROMPT.length : 0;
        continue;
      }
      if (char === "\t") {
        offset += this.tabSize - (offset % this.tabSize);
        continue;
      }
      const width = displayWidth(char);
      if (width === 0 || width === 1) {
        offset += width;
      } else {
        if ((offset + 1) % columns === 0) offset++;
        offset += 2;
      }
    }
    const cols = offset % columns;
    rows += (offset - cols) / columns;
    return { cols, rows };
  }

  /** The row and the column of the cursor, after the prompt. */
  getCursorPos(): { cols: number; rows: number } {
    return this._getDisplayPos(this._prompt + this.line.slice(0, this.cursor));
  }

  _getCursorPos(): { cols: number; rows: number } {
    return this.getCursorPos();
  }

  _moveCursor(dx: number): void {
    if (dx === 0) return;
    const oldPos = this.getCursorPos();
    this.cursor = Math.min(Math.max(this.cursor + dx, 0), this.line.length);
    const newPos = this.getCursorPos();
    if (oldPos.rows === newPos.rows) moveCursor(this.output, newPos.cols - oldPos.cols, 0);
    else this._refreshLine();
  }

  /** Act on one key of a terminal, as the line editor of Node does. */
  _ttyWrite(s: string | undefined, key?: Partial<Key>): void {
    const previousKey = this._previousKey;
    const pressed = key || {};
    this._previousKey = pressed;
    let resetPreviousCursorCols = true;
    if (!pressed.meta || pressed.name !== "y") this.#yanking = false;
    if ((pressed.name === "up" || pressed.name === "down") && !pressed.ctrl && !pressed.meta && !pressed.shift) {
      if (this.#substringSearch === null && !this.#isMultiline) this.#substringSearch = this.line.slice(0, this.cursor);
    } else if (this.#substringSearch !== null) {
      this.#substringSearch = null;
      if (this.history.length === this.historyIndex) this.historyIndex = -1;
    }
    if (typeof pressed.sequence === "string") {
      const code = pressed.sequence.codePointAt(0);
      if (code === 0x1f) {
        this.#undo();
        return;
      }
      if (code === 0x1e) {
        this.#redo();
        return;
      }
    }
    if (pressed.name === "escape") return;
    if (pressed.ctrl && pressed.shift) {
      if (pressed.name === "backspace") this._deleteLineLeft();
      else if (pressed.name === "delete") this._deleteLineRight();
    } else if (pressed.ctrl) {
      this.#ctrlKey(pressed.name);
    } else if (pressed.meta) {
      this.#metaKey(pressed.name);
    } else {
      resetPreviousCursorCols = this.#plainKey(s, pressed, previousKey);
    }
    if (resetPreviousCursorCols) this.#previousCursorCols = -1;
  }

  #ctrlKey(name: string | undefined): void {
    switch (name) {
      case "c":
        if (this.listenerCount("SIGINT") > 0) this.emit("SIGINT");
        else {
          this.close();
          this._questionReject?.(abortError(undefined, "Aborted with Ctrl+C"));
        }
        break;
      case "h":
        this._deleteLeft();
        break;
      case "d":
        if (this.cursor === 0 && this.line.length === 0) {
          this.close();
          this._questionReject?.(abortError(undefined, "Aborted with Ctrl+D"));
        } else if (this.cursor < this.line.length) {
          this._deleteRight();
        }
        break;
      case "u":
        this._deleteLineLeft();
        break;
      case "k":
        this._deleteLineRight();
        break;
      case "a":
        this._moveCursor(Number.NEGATIVE_INFINITY);
        break;
      case "e":
        this._moveCursor(Number.POSITIVE_INFINITY);
        break;
      case "b":
        this._moveCursor(-charLengthLeft(this.line, this.cursor));
        break;
      case "f":
        this._moveCursor(+charLengthAt(this.line, this.cursor));
        break;
      case "l":
        cursorTo(this.output, 0, 0);
        clearScreenDown(this.output);
        this._refreshLine();
        break;
      case "n":
        this._historyNext();
        break;
      case "p":
        this._historyPrev();
        break;
      case "y":
        this.#yank();
        break;
      case "z":
        this.#suspend();
        break;
      case "w":
      case "backspace":
        this._deleteWordLeft();
        break;
      case "delete":
        this._deleteWordRight();
        break;
      case "left":
        this._wordLeft();
        break;
      case "right":
        this._wordRight();
        break;
    }
  }

  /** Stop the process with `SIGTSTP`, as Ctrl+Z does, and take the terminal back at `SIGCONT`. */
  #suspend(): void {
    if (this.listenerCount("SIGTSTP") > 0) {
      this.emit("SIGTSTP");
      return;
    }
    const process = processGlobal();
    process.once("SIGCONT", () => {
      if (!this.paused) {
        this.pause();
        this.emit("SIGCONT");
      }
      this._setRawMode(true);
      this._refreshLine();
    });
    this._setRawMode(false);
    process.kill(process.pid, "SIGTSTP");
  }

  #metaKey(name: string | undefined): void {
    switch (name) {
      case "b":
        this._wordLeft();
        break;
      case "f":
        this._wordRight();
        break;
      case "d":
      case "delete":
        this._deleteWordRight();
        break;
      case "backspace":
        this._deleteWordLeft();
        break;
      case "y":
        this.#yankPop();
        break;
    }
  }

  /** Act on a key with no modifier; give whether the column to keep for up and down resets. */
  #plainKey(s: string | undefined, key: Partial<Key>, previousKey: Partial<Key> | null): boolean {
    if (this._sawReturnAt && key.name !== "enter") this._sawReturnAt = 0;
    switch (key.name) {
      case "return":
        this._sawReturnAt = Date.now();
        this._line();
        return true;
      case "enter":
        if (this._sawReturnAt === 0 || Date.now() - this._sawReturnAt > this.crlfDelay) this._line();
        this._sawReturnAt = 0;
        return true;
      case "backspace":
        this._deleteLeft();
        return true;
      case "delete":
        this._deleteRight();
        return true;
      case "left":
        this._moveCursor(-charLengthLeft(this.line, this.cursor));
        return true;
      case "right":
        this._moveCursor(+charLengthAt(this.line, this.cursor));
        return true;
      case "home":
        this._moveCursor(Number.NEGATIVE_INFINITY);
        return true;
      case "end":
        this._moveCursor(Number.POSITIVE_INFINITY);
        return true;
      case "up": {
        const cursorPos = this.getCursorPos();
        if (this.#isMultiline && cursorPos.rows > 0) this.#multilineMove(-1, this.line.split("\n"), cursorPos);
        else {
          this.#previousCursorCols = -1;
          this._historyPrev();
        }
        return false;
      }
      case "down": {
        const cursorPos = this.getCursorPos();
        const splitLines = this.line.split("\n");
        if (this.#isMultiline && cursorPos.rows < splitLines.length - 1) this.#multilineMove(1, splitLines, cursorPos);
        else {
          this.#previousCursorCols = -1;
          this._historyNext();
        }
        return false;
      }
      case "tab":
        if (typeof this.completer === "function" && this.isCompletionEnabled) {
          void this._tabComplete(previousKey?.name === "tab");
          return true;
        }
        break;
    }
    if (typeof s === "string" && s) {
      LINE_ENDING.lastIndex = 0;
      let lastIndex = 0;
      for (let match = LINE_ENDING.exec(s); match !== null; match = LINE_ENDING.exec(s)) {
        this._insertString(s.slice(lastIndex, match.index));
        ({ lastIndex } = LINE_ENDING);
        this._line();
        LINE_ENDING.lastIndex = lastIndex;
      }
      this._insertString(s.slice(lastIndex));
    }
    return true;
  }

  /** The lines of the input, as an async iterator that ends at `close`. */
  [Symbol.asyncIterator](): AsyncIterableIterator<string> {
    if (this.#lines === undefined) {
      const events = on(this, "line", { close: ["close"], highWaterMark: 1024 } as never) as AsyncIterableIterator<
        [string]
      >;
      this.#lines = {
        next: async () => {
          const result = await events.next();
          return result.done ? { done: true, value: undefined } : { done: false, value: result.value[0] };
        },
        return: async () => {
          await events.return?.();
          return { done: true, value: undefined };
        },
        [Symbol.asyncIterator]() {
          return this;
        },
      } as AsyncIterableIterator<string>;
    }
    return this.#lines;
  }

  [Symbol.dispose](): void {
    this.close();
  }
}
