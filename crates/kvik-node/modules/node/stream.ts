/**
 * The code of `node:stream`: `Stream`, `Readable`, `Writable`, `Duplex`, `Transform`, `PassThrough`, `pipeline`,
 * `finished`, and the helpers of Node. The classes are functions, as in Node, so
 * a CommonJS package can call `Readable.call(this)` and set the prototype itself. The states keep the fields of Node
 * under the names of Node (`_readableState`, `_writableState`), which some packages read.
 */

import { nextTick } from "kvik:internal/native";
import { encodingOf } from "kvik:internal/node/encoding";
import { abortError, coded, invalidArgType, invalidArgValue, unknownEncoding } from "kvik:internal/node/errors";
import { validateFunction, validateInteger } from "kvik:internal/node/validators";
import { AbortSignal as Signal } from "kvik:internal/web/events";
import { Buffer } from "node:buffer";
import { EventEmitter } from "node:events";

type Callback = (error?: Error | null) => void;
// biome-ignore lint/suspicious/noExplicitAny: object-mode stream chunks have no fixed type.
type Chunk = any;

/** A buffered write of a `Writable`. */
interface Pending {
  chunk: Chunk;
  encoding: string;
  callback: Callback;
}

/** The text of the chunks of a `Readable` with an encoding: a decoder that keeps the bytes of a split character. */
class Decoder {
  readonly encoding: string;
  readonly #text: TextDecoder | undefined;
  /** The bytes of one group: 3 for base64, 2 for UTF-16, and 1 for the encodings of one byte. UTF-16 also keeps a
   * high surrogate for the next chunk. */
  readonly #group: number;
  /** The bytes that wait for a full group. */
  #rest: Uint8Array | undefined;

  constructor(name: unknown) {
    const encoding = encodingOf(name ?? "utf8");
    if (encoding === undefined) throw unknownEncoding(name);
    this.encoding = encoding;
    if (encoding === "utf8") this.#text = new TextDecoder("utf-8", { ignoreBOM: true });
    this.#group = encoding === "base64" || encoding === "base64url" ? 3 : encoding === "utf16le" ? 2 : 1;
  }

  /** The text of `bytes`, without the bytes of a character that the next chunk ends. */
  write(bytes: Uint8Array): string {
    if (!ArrayBuffer.isView(bytes)) {
      throw invalidArgType("buf", "an instance of Buffer, TypedArray, or DataView", bytes);
    }
    if (this.#text !== undefined) return this.#text.decode(bytes, { stream: true });
    if (this.#group === 1) return toBuffer(bytes).toString(this.encoding as never);
    const all = this.#rest === undefined ? bytes : Buffer.concat([this.#rest, bytes]);
    let whole = all.length - (all.length % this.#group);
    if (this.#group === 2 && whole > 0 && (all[whole - 1] as number) >= 0xd8 && (all[whole - 1] as number) <= 0xdb) {
      whole -= 2;
    }
    this.#rest = whole < all.length ? all.subarray(whole) : undefined;
    return toBuffer(all.subarray(0, whole)).toString(this.encoding as never);
  }

  /** The text of the kept bytes. */
  end(): string {
    if (this.#text !== undefined) return this.#text.decode();
    const rest = this.#rest;
    this.#rest = undefined;
    return rest === undefined ? "" : toBuffer(rest).toString(this.encoding as never);
  }
}

/** The state of the readable side of a stream, with the fields of Node. */
class ReadableState {
  objectMode: boolean;
  highWaterMark: number;
  /** The chunks from `bufferIndex` on. */
  buffer: Chunk[] = [];
  bufferIndex = 0;
  length = 0;
  pipes: Writing[] = [];
  /** `null` before the first `data` listener or `resume`, `true` while flowing, `false` after `pause`. */
  flowing: boolean | null = null;
  ended = false;
  endEmitted = false;
  reading = false;
  constructed = true;
  sync = true;
  needReadable = false;
  emittedReadable = false;
  readableListening = false;
  resumeScheduled = false;
  paused: boolean | null = null;
  errorEmitted = false;
  emitClose: boolean;
  autoDestroy: boolean;
  destroyed = false;
  errored: Error | null = null;
  closed = false;
  closeEmitted = false;
  defaultEncoding: string;
  /** The writers that `pipe` waits on for `drain`. */
  awaitDrain = new Set<Writing>();
  readingMore = false;
  dataEmitted = false;
  eofReadablePending = false;
  decoder: Decoder | null = null;
  encoding: string | null = null;
  /** `false` when a duplex has no readable side. */
  readable = true;

  constructor(options: Options | undefined, isDuplex: boolean) {
    this.objectMode = Boolean(options?.objectMode || (isDuplex && options?.readableObjectMode));
    this.highWaterMark = highWaterMarkOf(options, "readableHighWaterMark", isDuplex, this.objectMode);
    this.emitClose = options?.emitClose !== false;
    this.autoDestroy = options?.autoDestroy !== false;
    this.defaultEncoding = options?.defaultEncoding ?? "utf8";
    if (options?.encoding) {
      this.decoder = new Decoder(options.encoding);
      this.encoding = this.decoder.encoding;
    }
  }
}

/** The state of the writable side of a stream, with the fields of Node. */
class WritableState {
  objectMode: boolean;
  highWaterMark: number;
  finalCalled = false;
  needDrain = false;
  ending = false;
  ended = false;
  finished = false;
  destroyed = false;
  decodeStrings: boolean;
  defaultEncoding: string;
  length = 0;
  writing = false;
  corked = 0;
  sync = true;
  bufferProcessing = false;
  onwrite: Callback;
  writecb: Callback | null = null;
  writelen = 0;
  /** The callbacks of the writes that ended in one tick, called together after it. */
  afterWritePending = false;
  afterWriteTickInfo: { count: number; cb: Callback; stream: Writing; state: WritableState } | null = null;
  buffered: (Pending | null)[] = [];
  bufferedIndex = 0;
  allBuffers = true;
  allNoop = true;
  pendingcb = 0;
  constructed = true;
  prefinished = false;
  errorEmitted = false;
  emitClose: boolean;
  autoDestroy: boolean;
  errored: Error | null = null;
  closed = false;
  closeEmitted = false;
  /** The callbacks of `end`. */
  onFinished: Callback[] = [];
  /** `false` when a duplex has no writable side. */
  writable = true;

  constructor(options: Options | undefined, stream: Writing, isDuplex: boolean) {
    this.objectMode = Boolean(options?.objectMode || (isDuplex && options?.writableObjectMode));
    this.highWaterMark = highWaterMarkOf(options, "writableHighWaterMark", isDuplex, this.objectMode);
    this.decodeStrings = options?.decodeStrings !== false;
    const encoding = options?.defaultEncoding;
    if (encoding != null && encodingOf(encoding) === undefined) throw unknownEncoding(encoding);
    this.defaultEncoding = encoding ?? "utf8";
    this.emitClose = options?.emitClose !== false;
    this.autoDestroy = options?.autoDestroy !== false;
    this.onwrite = (error) => onwrite(stream, error);
  }
}

/** The options of the constructors, as Node takes them. */
interface Options {
  highWaterMark?: number | null;
  readableHighWaterMark?: number;
  writableHighWaterMark?: number;
  objectMode?: boolean;
  readableObjectMode?: boolean;
  writableObjectMode?: boolean;
  encoding?: string;
  defaultEncoding?: string;
  decodeStrings?: boolean;
  emitClose?: boolean;
  autoDestroy?: boolean;
  allowHalfOpen?: boolean;
  readable?: boolean;
  writable?: boolean;
  signal?: AbortSignal;
  read?: (this: Readable, size: number) => void;
  write?: (this: Writable, chunk: Chunk, encoding: string, callback: Callback) => void;
  writev?: (this: Writable, chunks: Pending[], callback: Callback) => void;
  final?: (this: Writable, callback: Callback) => void;
  destroy?: (this: Streaming, error: Error | null, callback: Callback) => void;
  transform?: (this: Transforming, chunk: Chunk, encoding: string, callback: TransformCallback) => void;
  flush?: (this: Transforming, callback: TransformCallback) => void;
}

type TransformCallback = (error?: Error | null, data?: Chunk) => void;

/** A stream of this module, as the functions here see it. */
interface Streaming extends EventEmitter {
  _readableState?: ReadableState;
  _writableState?: WritableState;
  destroyed: boolean;
  destroy: (error?: Error | null, callback?: Callback) => this;
  // biome-ignore lint/style/useConsistentMethodSignatures: subclasses override this prototype method.
  _destroy(error: Error | null, callback: Callback): void;
}

/** A readable stream. */
interface Reading extends Streaming {
  _readableState: ReadableState;
  // biome-ignore lint/style/useConsistentMethodSignatures: subclasses override this prototype method.
  _read(size: number): void;
  read: (n?: number) => Chunk;
  push: (chunk: Chunk, encoding?: string) => boolean;
  pause: () => this;
  resume: () => this;
  unpipe: (dest?: Writing) => this;
  readable: boolean;
  writable?: boolean;
  allowHalfOpen?: boolean;
  [Symbol.asyncIterator]: () => AsyncIterator<Chunk>;
}

/** A writable stream. */
interface Writing extends Streaming {
  _writableState: WritableState;
  // biome-ignore lint/style/useConsistentMethodSignatures: subclasses override this prototype method.
  _write(chunk: Chunk, encoding: string, callback: Callback): void;
  // biome-ignore lint/style/useConsistentMethodSignatures: subclasses override this prototype method.
  _writev?(chunks: Pending[], callback: Callback): void;
  // biome-ignore lint/style/useConsistentMethodSignatures: subclasses override this prototype method.
  _final?(callback: Callback): void;
  write: (chunk: Chunk, encoding?: string | Callback, callback?: Callback) => boolean;
  end: (chunk?: Chunk, encoding?: string | Callback, callback?: Callback) => this;
  writable: boolean;
  readable?: boolean;
  writableNeedDrain?: boolean;
}

/** A transform stream. */
type Transforming = Reading &
  Writing & {
    _transform: (chunk: Chunk, encoding: string, callback: TransformCallback) => void;
    _flush?: (callback: TransformCallback) => void;
    pendingTransform: Callback | null;
  };

/** Any object with listeners, as `finished` and `pipeline` take a stream of another library. */
type Loose = EventEmitter & {
  [key: string]: unknown;
  _readableState?: ReadableState;
  _writableState?: WritableState;
};

const nop = (): void => {};

let defaultBytes = 64 * 1024;
let defaultObjects = 16;

/** The default `highWaterMark`: 65536 bytes, or 16 objects. */
export function getDefaultHighWaterMark(objectMode: boolean): number {
  return objectMode ? defaultObjects : defaultBytes;
}

/** Set the default `highWaterMark` of new streams. */
export function setDefaultHighWaterMark(objectMode: boolean, value: number): void {
  validateInteger(value, "value", 0);
  if (objectMode) defaultObjects = value;
  else defaultBytes = value;
}

/** The `highWaterMark` of one side from `options`, or the default. */
function highWaterMarkOf(options: Options | undefined, key: string, isDuplex: boolean, objectMode: boolean): number {
  const value = options?.highWaterMark ?? (isDuplex ? (options as Record<string, unknown> | undefined)?.[key] : null);
  if (value === null || value === undefined) return getDefaultHighWaterMark(objectMode);
  if (!Number.isInteger(value) || (value as number) < 0) {
    throw invalidArgValue(options?.highWaterMark == null ? `options.${key}` : "options.highWaterMark", value);
  }
  return value as number;
}

/** `bytes` as a `Buffer` on the same memory. */
function toBuffer(bytes: ArrayBufferView): Buffer {
  return bytes instanceof Buffer ? bytes : Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
}

const destroyedError = (method: string): Error =>
  coded(Error, "ERR_STREAM_DESTROYED", `Cannot call ${method} after a stream was destroyed`);
const prematureClose = (): Error => coded(Error, "ERR_STREAM_PREMATURE_CLOSE", "Premature close");
const notImplemented = (method: string): Error =>
  coded(Error, "ERR_METHOD_NOT_IMPLEMENTED", `The ${method} method is not implemented`);
const multipleCallback = (): Error => coded(Error, "ERR_MULTIPLE_CALLBACK", "Callback called multiple times");
const invalidChunk = (chunk: unknown): Error =>
  invalidArgType("chunk", "of type string or an instance of Buffer, TypedArray, or DataView", chunk);

/** Destroy `this`: set the error, call `_destroy`, and emit `error` and `close` in a later tick. */
function destroy(this: Streaming, error?: Error | null, callback?: Callback): Streaming {
  const r = this._readableState;
  const w = this._writableState;
  if (w?.destroyed || r?.destroyed) {
    if (typeof callback === "function") callback();
    return this;
  }
  setErrored(error, w, r);
  if (w) w.destroyed = true;
  if (r) r.destroyed = true;
  let called = false;
  const done: Callback = (failure) => {
    if (called) return;
    called = true;
    setErrored(failure, w, r);
    if (w) w.closed = true;
    if (r) r.closed = true;
    if (typeof callback === "function") callback(failure);
    if (failure) nextTick(emitErrorClose, this, failure);
    else nextTick(emitClose, this);
  };
  try {
    this._destroy(error ?? null, done);
  } catch (failure) {
    done(failure as Error);
  }
  return this;
}

/** Keep `error` as the error of each side that has none. */
function setErrored(error: Error | null | undefined, w?: WritableState, r?: ReadableState): void {
  if (!error) return;
  if (w && !w.errored) w.errored = error;
  if (r && !r.errored) r.errored = error;
}

function emitErrorClose(stream: Streaming, error: Error): void {
  emitError(stream, error);
  emitClose(stream);
}

function emitClose(stream: Streaming): void {
  const r = stream._readableState;
  const w = stream._writableState;
  if (w) w.closeEmitted = true;
  if (r) r.closeEmitted = true;
  if (w?.emitClose || r?.emitClose) stream.emit("close");
}

function emitError(stream: Streaming, error: Error): void {
  const r = stream._readableState;
  const w = stream._writableState;
  if (w?.errorEmitted || r?.errorEmitted) return;
  if (w) w.errorEmitted = true;
  if (r) r.errorEmitted = true;
  stream.emit("error", error);
}

/** Destroy `stream` with `error` when it destroys itself, or else emit the error. */
function errorOrDestroy(stream: Streaming, error: Error, sync = false): void {
  const r = stream._readableState;
  const w = stream._writableState;
  if (w?.destroyed || r?.destroyed) return;
  if (r?.autoDestroy || w?.autoDestroy) {
    stream.destroy(error);
    return;
  }
  setErrored(error, w, r);
  if (sync) nextTick(emitError, stream, error);
  else emitError(stream, error);
}

/** Destroy any stream with `error`, as `pipeline` and the iterator do. */
function destroyer(stream: Loose, error?: Error | null): void {
  if (!stream || isDestroyed(stream)) return;
  if (!error && !isFinished(stream)) error = abortError();
  if (typeof stream.destroy === "function") (stream as unknown as Streaming).destroy(error);
  else if (typeof stream.close === "function") (stream.close as () => void)();
}

/** The default `_destroy`: pass the error on. */
function destroyDefault(error: Error | null, callback: Callback): void {
  callback(error);
}

/** The getters of the shared fields. */
const common: PropertyDescriptorMap = {
  destroyed: {
    get(this: Streaming) {
      const state = this._writableState ?? this._readableState;
      return state ? state.destroyed : false;
    },
    set(this: Streaming, value: boolean) {
      if (this._readableState) this._readableState.destroyed = value;
      if (this._writableState) this._writableState.destroyed = value;
    },
  },
  closed: {
    get(this: Streaming) {
      return (this._writableState ?? this._readableState)?.closed ?? false;
    },
  },
  errored: {
    get(this: Streaming) {
      return (this._writableState ?? this._readableState)?.errored ?? null;
    },
  },
};

/** Destroy `stream` when `signal` aborts. */
function bindSignal(stream: Streaming, signal: AbortSignal): void {
  const onAbort = () => stream.destroy(abortError(signal));
  if (signal.aborted) onAbort();
  else {
    signal.addEventListener("abort", onAbort, { once: true });
    finished(stream as never, () => signal.removeEventListener("abort", onAbort));
  }
}

/** The function `Stream` of Node: an `EventEmitter` with the legacy `pipe`. */
function Stream(this: EventEmitter, options?: object): void {
  EventEmitter.call(this, options);
}
Object.setPrototypeOf(Stream.prototype, EventEmitter.prototype);
Object.setPrototypeOf(Stream, EventEmitter);

/** The legacy `pipe` of a `Stream` that is no `Readable`: write each `data` to `dest`, and pause while it drains. */
Stream.prototype.pipe = function pipe(this: Loose, dest: Loose, options?: { end?: boolean }): Loose {
  const ondata = (chunk: unknown) => {
    if (dest.writable && (dest.write as (c: unknown) => boolean)(chunk) === false && this.pause) {
      (this.pause as () => void)();
    }
  };
  const ondrain = () => {
    if (this.readable && this.resume) (this.resume as () => void)();
  };
  let ended = false;
  const onend = () => {
    if (ended) return;
    ended = true;
    (dest.end as () => void)();
  };
  const onclose = () => {
    if (ended) return;
    ended = true;
    if (typeof dest.destroy === "function") (dest.destroy as () => void)();
  };
  const cleanup = () => {
    this.removeListener("data", ondata);
    dest.removeListener("drain", ondrain);
    this.removeListener("end", onend);
    this.removeListener("close", onclose);
    this.removeListener("error", onerror);
    dest.removeListener("error", onerror);
    this.removeListener("end", cleanup);
    this.removeListener("close", cleanup);
    dest.removeListener("close", cleanup);
  };
  function onerror(this: EventEmitter, error: Error) {
    cleanup();
    if (this.listenerCount("error") === 0) this.emit("error", error);
  }
  this.on("data", ondata);
  dest.on("drain", ondrain);
  if (!dest._isStdio && options?.end !== false) {
    this.on("end", onend);
    this.on("close", onclose);
  }
  this.prependListener("error", onerror);
  dest.prependListener("error", onerror);
  this.on("end", cleanup);
  this.on("close", cleanup);
  dest.on("close", cleanup);
  dest.emit("pipe", this);
  return dest;
};

/** The function `Readable` of Node. */
function Readable(this: Reading, options?: Options): Reading | undefined {
  if (!(this instanceof Readable)) return new (Readable as unknown as new (options?: Options) => Reading)(options);
  const isDuplex = this instanceof Duplex;
  this._readableState = new ReadableState(options, isDuplex);
  if (options) {
    if (typeof options.read === "function") this._read = options.read;
    if (typeof options.destroy === "function") this._destroy = options.destroy;
    if (options.signal && !isDuplex) bindSignal(this, options.signal);
  }
  Stream.call(this, options);
  return undefined;
}
Object.setPrototypeOf(Readable.prototype, Stream.prototype);
Object.setPrototypeOf(Readable, Stream);

const readableProto = Readable.prototype as Record<string | symbol, unknown>;

readableProto.destroy = destroy as Reading["destroy"];
readableProto._destroy = destroyDefault;

readableProto._read = function _read(): void {
  throw notImplemented("_read()");
};

readableProto.push = function push(this: Reading, chunk: Chunk, encoding?: string): boolean {
  return addChunkOf(this, chunk, encoding, false);
};

readableProto.unshift = function unshift(this: Reading, chunk: Chunk, encoding?: string): boolean {
  return addChunkOf(this, chunk, encoding, true);
};

/** Add `chunk` from `push` or `unshift`, and say whether the stream wants more. */
function addChunkOf(stream: Reading, chunk: Chunk, encoding: string | undefined, front: boolean): boolean {
  const state = stream._readableState;
  let error: Error | undefined;
  if (!state.objectMode && chunk !== undefined) {
    if (typeof chunk === "string") {
      encoding = encoding || state.defaultEncoding;
      if (state.encoding !== encoding) {
        if (front && state.encoding) chunk = Buffer.from(chunk, encoding as never).toString(state.encoding as never);
        else {
          chunk = Buffer.from(chunk, encoding as never);
          encoding = "";
        }
      }
    } else if (ArrayBuffer.isView(chunk)) {
      chunk = toBuffer(chunk);
      encoding = "";
    } else if (chunk !== null && chunk !== undefined) {
      error = invalidChunk(chunk);
    }
  }
  if (error) {
    errorOrDestroy(stream, error);
  } else if (chunk === null) {
    state.reading = false;
    onEofChunk(stream, state);
  } else if (state.objectMode || (chunk as { length: number } | undefined)?.length) {
    if (front) {
      if (state.endEmitted) {
        errorOrDestroy(stream, coded(Error, "ERR_STREAM_UNSHIFT_AFTER_END_EVENT", "stream.unshift() after end event"));
      } else if (state.destroyed || state.errored) {
        return false;
      } else {
        addChunk(stream, state, chunk, true);
      }
    } else if (state.ended) {
      errorOrDestroy(stream, coded(Error, "ERR_STREAM_PUSH_AFTER_EOF", "stream.push() after EOF"));
    } else if (state.destroyed || state.errored) {
      return false;
    } else {
      state.reading = false;
      if (state.decoder && !encoding) {
        chunk = state.decoder.write(chunk as Uint8Array);
        if (state.objectMode || (chunk as string).length !== 0) addChunk(stream, state, chunk, false);
        else maybeReadMore(stream, state);
      } else {
        addChunk(stream, state, chunk, false);
      }
    }
  } else if (!front) {
    state.reading = false;
    maybeReadMore(stream, state);
  }
  return !state.ended && (state.length < state.highWaterMark || state.length === 0);
}

/** Emit `chunk` at once when the stream flows with nothing buffered, or else buffer it. */
function addChunk(stream: Reading, state: ReadableState, chunk: Chunk, front: boolean): void {
  if (state.flowing && state.length === 0 && !state.sync && stream.listenerCount("data") > 0) {
    state.awaitDrain.clear();
    state.dataEmitted = true;
    stream.emit("data", chunk);
  } else {
    state.length += state.objectMode ? 1 : (chunk as { length: number }).length;
    if (!front) state.buffer.push(chunk);
    else if (state.bufferIndex > 0) state.buffer[--state.bufferIndex] = chunk;
    else state.buffer.unshift(chunk);
    if (state.needReadable) emitReadable(stream);
  }
  maybeReadMore(stream, state);
}

function onEofChunk(stream: Reading, state: ReadableState): void {
  if (state.ended) return;
  if (state.decoder) {
    const rest = state.decoder.end();
    if (rest.length > 0) {
      state.buffer.push(rest);
      state.length += state.objectMode ? 1 : rest.length;
    }
  }
  state.ended = true;
  if (state.sync) {
    if (state.flowing || state.needReadable || stream.listenerCount("readable") > 0) emitReadable(stream);
    else state.eofReadablePending = true;
  } else {
    state.needReadable = false;
    state.emittedReadable = true;
    emitReadableNow(stream);
  }
}

function emitReadable(stream: Reading): void {
  const state = stream._readableState;
  state.needReadable = false;
  if (!state.emittedReadable) {
    state.emittedReadable = true;
    nextTick(emitReadableNow, stream);
  }
}

function emitReadableNow(stream: Reading): void {
  const state = stream._readableState;
  if (!state.destroyed && !state.errored && (state.length || state.ended)) {
    stream.emit("readable");
    state.emittedReadable = false;
  }
  state.needReadable = !state.flowing && !state.ended && state.length <= state.highWaterMark;
  flow(stream);
}

/** Read ahead in a later tick, up to the `highWaterMark`. */
function maybeReadMore(stream: Reading, state: ReadableState): void {
  if (!state.readingMore && state.constructed) {
    state.readingMore = true;
    nextTick(readMore, stream, state);
  }
}

function readMore(stream: Reading, state: ReadableState): void {
  while (
    !state.reading &&
    !state.ended &&
    (state.length < state.highWaterMark || (state.flowing && state.length === 0))
  ) {
    const length = state.length;
    stream.read(0);
    if (length === state.length) break;
  }
  state.readingMore = false;
}

/** How many bytes or objects a `read(n)` takes. */
function howMuchToRead(n: number, state: ReadableState): number {
  if (n <= 0 || (state.length === 0 && state.ended)) return 0;
  if (state.objectMode) return 1;
  if (Number.isNaN(n)) {
    if ((!state.decoder || state.flowing) && state.length) return (first(state) as { length: number }).length;
    return state.length;
  }
  if (n <= state.length) return n;
  return state.ended ? state.length : 0;
}

readableProto.read = function read(this: Reading, n?: number): Chunk {
  if (n === undefined) n = Number.NaN;
  else if (!Number.isInteger(n)) n = Number.parseInt(n as unknown as string, 10);
  const state = this._readableState;
  const asked = n;
  if (n > state.highWaterMark) {
    if (n > 1_073_741_824)
      throw coded(
        RangeError,
        "ERR_OUT_OF_RANGE",
        `The value of "size" is out of range. It must be <= 1GiB. Received ${n}`,
      );
    state.highWaterMark = 2 ** Math.ceil(Math.log2(n));
  }
  if (n !== 0) state.emittedReadable = state.eofReadablePending = false;
  if (
    n === 0 &&
    state.needReadable &&
    ((state.highWaterMark !== 0 ? state.length >= state.highWaterMark : state.length > 0) || state.ended)
  ) {
    if (state.length === 0 && state.ended) endReadable(this);
    else emitReadable(this);
    return null;
  }
  n = howMuchToRead(n, state);
  if (n === 0 && state.ended) {
    if (state.length === 0) endReadable(this);
    return null;
  }
  let doRead = state.needReadable;
  if (state.length === 0 || state.length - n < state.highWaterMark) doRead = true;
  if (state.ended || state.reading || state.destroyed || state.errored || !state.constructed) {
    doRead = false;
  } else if (doRead) {
    state.reading = true;
    state.sync = true;
    if (state.length === 0) state.needReadable = true;
    try {
      this._read(state.highWaterMark);
    } catch (error) {
      errorOrDestroy(this, error as Error);
    }
    state.sync = false;
    if (!state.reading) n = howMuchToRead(asked, state);
  }
  const result = n > 0 ? fromList(n, state) : null;
  if (result === null) {
    state.needReadable = state.length <= state.highWaterMark;
    n = 0;
  } else {
    state.length -= n;
    state.awaitDrain.clear();
  }
  if (state.length === 0) {
    if (!state.ended) state.needReadable = true;
    if (asked !== n && state.ended) endReadable(this);
  }
  if (result !== null && !state.errorEmitted && !state.closeEmitted) {
    state.dataEmitted = true;
    this.emit("data", result);
  }
  return result;
};

/** The first buffered chunk, as `fromList` and `howMuchToRead` see it. */
function first(state: ReadableState): Chunk {
  return state.buffer[state.bufferIndex];
}

/** Remove the first buffered chunk and give it. The array moves only once half of it is read, as in Node. */
function shift(state: ReadableState): Chunk {
  const buffer = state.buffer;
  const chunk = buffer[state.bufferIndex];
  buffer[state.bufferIndex++] = undefined;
  if (state.bufferIndex === buffer.length) {
    buffer.length = 0;
    state.bufferIndex = 0;
  } else if (state.bufferIndex > 1024 && state.bufferIndex * 2 >= buffer.length) {
    buffer.splice(0, state.bufferIndex);
    state.bufferIndex = 0;
  }
  return chunk;
}

/** Take `n` bytes, or one object, from the buffer. */
function fromList(n: number, state: ReadableState): Chunk {
  if (state.length === 0) return null;
  if (state.objectMode) return shift(state);
  const buffer = state.buffer;
  if (n >= state.length) {
    const parts = state.bufferIndex === 0 ? buffer : buffer.slice(state.bufferIndex);
    const all = state.decoder
      ? parts.join("")
      : parts.length === 1
        ? parts[0]
        : Buffer.concat(parts as Uint8Array[], state.length);
    state.buffer = [];
    state.bufferIndex = 0;
    return all;
  }
  const head = first(state) as string | Buffer;
  if (n < head.length) {
    buffer[state.bufferIndex] = head.slice(n);
    return head.slice(0, n);
  }
  if (n === head.length) return shift(state);
  if (state.decoder) {
    let text = "";
    while (text.length < n) {
      const part = first(state) as string;
      const need = n - text.length;
      if (part.length <= need) {
        text += part;
        shift(state);
      } else {
        text += part.slice(0, need);
        buffer[state.bufferIndex] = part.slice(need);
      }
    }
    return text;
  }
  const out = Buffer.allocUnsafe(n);
  let filled = 0;
  while (filled < n) {
    const part = first(state) as Buffer;
    const need = n - filled;
    if (part.length <= need) {
      out.set(part, filled);
      filled += part.length;
      shift(state);
    } else {
      out.set(part.subarray(0, need), filled);
      buffer[state.bufferIndex] = part.subarray(need);
      filled += need;
    }
  }
  return out;
}

function endReadable(stream: Reading): void {
  const state = stream._readableState;
  if (!state.endEmitted) {
    state.ended = true;
    nextTick(endReadableNow, state, stream);
  }
}

function endReadableNow(state: ReadableState, stream: Reading): void {
  if (state.errored || state.closeEmitted || state.endEmitted || state.length !== 0) return;
  state.endEmitted = true;
  stream.emit("end");
  if (stream.writable && stream.allowHalfOpen === false) {
    nextTick(() => (stream as unknown as Writing).end());
  } else if (state.autoDestroy) {
    const w = stream._writableState;
    if (!w || (w.autoDestroy && (w.finished || w.writable === false))) stream.destroy();
  }
}

readableProto.on = function on(this: Reading, name: string | symbol, listener: (...args: unknown[]) => void) {
  const result = EventEmitter.prototype.on.call(this, name, listener);
  const state = this._readableState;
  if (name === "data") {
    state.readableListening = this.listenerCount("readable") > 0;
    if (state.flowing !== false) this.resume();
  } else if (name === "readable") {
    if (!state.endEmitted && !state.readableListening) {
      state.readableListening = state.needReadable = true;
      state.flowing = false;
      state.emittedReadable = false;
      if (state.length) emitReadable(this);
      else {
        if (state.eofReadablePending) {
          state.eofReadablePending = false;
          emitReadable(this);
        }
        if (!state.reading) nextTick(() => this.read(0));
      }
    }
  }
  return result;
};
readableProto.addListener = readableProto.on;

readableProto.removeListener = function removeListener(
  this: Reading,
  name: string | symbol,
  listener: (...args: unknown[]) => void,
) {
  const result = EventEmitter.prototype.removeListener.call(this, name, listener);
  if (name === "readable") nextTick(updateReadableListening, this);
  return result;
};
readableProto.off = readableProto.removeListener;

readableProto.removeAllListeners = function removeAllListeners(this: Reading, name?: string | symbol) {
  const result = EventEmitter.prototype.removeAllListeners.call(this, name as string);
  if (name === "readable" || name === undefined) nextTick(updateReadableListening, this);
  return result;
};

function updateReadableListening(stream: Reading): void {
  const state = stream._readableState;
  state.readableListening = stream.listenerCount("readable") > 0;
  if (state.resumeScheduled && state.paused === false) state.flowing = true;
  else if (stream.listenerCount("data") > 0) stream.resume();
  else if (!state.readableListening) state.flowing = null;
}

readableProto.resume = function resume(this: Reading) {
  const state = this._readableState;
  if (state.destroyed) return this;
  if (!state.flowing) {
    state.flowing = !state.readableListening;
    if (!state.resumeScheduled) {
      state.resumeScheduled = true;
      nextTick(resumeNow, this, state);
    }
  }
  state.paused = false;
  return this;
};

function resumeNow(stream: Reading, state: ReadableState): void {
  if (!state.reading) stream.read(0);
  state.resumeScheduled = false;
  stream.emit("resume");
  flow(stream);
  if (state.flowing && !state.reading) stream.read(0);
}

readableProto.pause = function pause(this: Reading) {
  const state = this._readableState;
  if (state.destroyed) return this;
  if (state.flowing !== false) {
    state.flowing = false;
    this.emit("pause");
  }
  state.paused = true;
  return this;
};

readableProto.isPaused = function isPaused(this: Reading): boolean {
  const state = this._readableState;
  return state.paused === true || state.flowing === false;
};

function flow(stream: Reading): void {
  const state = stream._readableState;
  while (state.flowing && stream.read() !== null);
}

readableProto.setEncoding = function setEncoding(this: Reading, encoding: string) {
  const state = this._readableState;
  const decoder = new Decoder(encoding);
  state.decoder = decoder;
  state.encoding = decoder.encoding;
  let text = "";
  for (let i = state.bufferIndex; i < state.buffer.length; i++) {
    const chunk = state.buffer[i];
    text += typeof chunk === "string" ? chunk : decoder.write(chunk as Uint8Array);
  }
  if (state.ended) text += decoder.end();
  state.buffer = text === "" ? [] : [text];
  state.bufferIndex = 0;
  state.length = text.length;
  return this;
};

readableProto.pipe = function pipe(this: Reading, dest: Writing, options?: { end?: boolean }): Writing {
  const state = this._readableState;
  state.pipes.push(dest);
  const stdio = (globalThis as { process?: { stdout?: unknown; stderr?: unknown } }).process;
  const doEnd =
    options?.end !== false &&
    !(dest as { _isStdio?: boolean })._isStdio &&
    dest !== stdio?.stdout &&
    dest !== stdio?.stderr;
  const unpipe = () => this.unpipe(dest);
  const onend = () => dest.end();
  const endFn = doEnd ? onend : unpipe;
  if (state.endEmitted) nextTick(endFn);
  else this.once("end", endFn);

  let ondrain: (() => void) | undefined;
  let cleanedUp = false;
  const onunpipe = (readable: Reading, info: { hasUnpiped: boolean }) => {
    if (readable === this && info?.hasUnpiped === false) {
      info.hasUnpiped = true;
      cleanup();
    }
  };
  const cleanup = () => {
    dest.removeListener("close", onclose);
    dest.removeListener("finish", onfinish);
    if (ondrain) dest.removeListener("drain", ondrain);
    dest.removeListener("error", onerror);
    dest.removeListener("unpipe", onunpipe);
    this.removeListener("end", onend);
    this.removeListener("end", unpipe);
    this.removeListener("data", ondata);
    cleanedUp = true;
    if (ondrain && state.awaitDrain.size > 0) ondrain();
  };
  const pause = () => {
    if (!cleanedUp && state.pipes.includes(dest)) {
      state.awaitDrain.add(dest);
      this.pause();
    }
    if (!ondrain) {
      ondrain = () => {
        state.awaitDrain.delete(dest);
        if (state.awaitDrain.size === 0 && this.listenerCount("data") > 0) this.resume();
      };
      dest.on("drain", ondrain);
    }
  };
  const ondata = (chunk: Chunk) => {
    try {
      if (dest.write(chunk) === false) pause();
    } catch (error) {
      dest.destroy(error as Error);
    }
  };
  const onerror = (error: Error) => {
    unpipe();
    dest.removeListener("error", onerror);
    if (dest.listenerCount("error") === 0) {
      const destState = dest._writableState ?? dest._readableState;
      if (destState && !destState.errorEmitted) errorOrDestroy(dest, error);
      else dest.emit("error", error);
    }
  };
  const onclose = () => {
    dest.removeListener("finish", onfinish);
    unpipe();
  };
  const onfinish = () => {
    dest.removeListener("close", onclose);
    unpipe();
  };
  dest.on("unpipe", onunpipe);
  this.on("data", ondata);
  dest.prependListener("error", onerror);
  dest.once("close", onclose);
  dest.once("finish", onfinish);
  dest.emit("pipe", this);
  if (dest.writableNeedDrain === true) pause();
  else if (!state.flowing) this.resume();
  return dest;
};

readableProto.unpipe = function unpipe(this: Reading, dest?: Writing) {
  const state = this._readableState;
  if (state.pipes.length === 0) return this;
  if (!dest) {
    const dests = state.pipes;
    state.pipes = [];
    this.pause();
    for (const each of dests) each.emit("unpipe", this, { hasUnpiped: false });
    return this;
  }
  const index = state.pipes.indexOf(dest);
  if (index === -1) return this;
  state.pipes.splice(index, 1);
  if (state.pipes.length === 0) this.pause();
  dest.emit("unpipe", this, { hasUnpiped: false });
  return this;
};

readableProto.wrap = function wrap(this: Reading, stream: Loose) {
  let paused = false;
  stream.on("data", (chunk: Chunk) => {
    if (!this.push(chunk) && typeof stream.pause === "function") {
      paused = true;
      (stream.pause as () => void)();
    }
  });
  stream.on("end", () => this.push(null));
  stream.on("error", (error: Error) => errorOrDestroy(this, error));
  stream.on("close", () => this.destroy());
  stream.on("destroy", () => this.destroy());
  this._read = () => {
    if (paused && typeof stream.resume === "function") {
      paused = false;
      (stream.resume as () => void)();
    }
  };
  return this;
};

readableProto[Symbol.asyncIterator] = function asyncIterator(this: Reading) {
  return iterate(this, undefined);
};

readableProto.iterator = function iterator(this: Reading, options?: { destroyOnReturn?: boolean }) {
  return iterate(this, options);
};

/** The prototype of the async iterators of the language, which gives `Symbol.asyncIterator`. */
const AsyncIteratorPrototype = Object.getPrototypeOf(Object.getPrototypeOf(async function* () {}).prototype);

/** A call of `next`, `return`, or `throw` that waits for the call before it. */
interface Request {
  type: "next" | "return" | "throw";
  value: unknown;
  resolve: (result: IteratorResult<Chunk>) => void;
  reject: (error: unknown) => void;
}

/**
 * The async iterator of `stream`, as Node gives it: `next` reads on each `readable` and settles at once when a chunk is
 * buffered. A `return` destroys the stream, unless `destroyOnReturn` is false. Calls that come while one waits run in
 * order after it.
 */
function iterate(stream: Reading, options?: { destroyOnReturn?: boolean }): AsyncIterator<Chunk> & { stream: Reading } {
  let wake = nop;
  /** `undefined` while active, `null` after a clean end, or the error. */
  let error: Error | null | undefined;
  let started = false;
  let completed = false;
  let inFlight = false;
  let draining = false;
  const queue: Request[] = [];
  let cleanup = nop;

  const onReadable = () => {
    const resolve = wake;
    wake = nop;
    resolve();
  };
  const wait = () =>
    new Promise<void>((resolve) => {
      wake = resolve;
    });

  const start = () => {
    started = true;
    stream.on("readable", onReadable);
    cleanup = finished(stream as never, { writable: false }, (failure?: Error | null) => {
      error = failure ? (error ?? failure) : null;
      onReadable();
    });
  };

  const finalize = () => {
    completed = true;
    if ((error || options?.destroyOnReturn !== false) && (error === undefined || stream._readableState.autoDestroy)) {
      destroyer(stream as unknown as Loose, null);
    } else {
      stream.off("readable", onReadable);
      cleanup();
    }
  };

  const fail = (failure: unknown, reject: (error: unknown) => void) => {
    error = error ?? (failure as Error);
    finalize();
    reject(error);
  };

  /** Settle a request after the one in flight. A request that settles at once calls back here: one loop runs. */
  const drain = () => {
    if (draining) return;
    draining = true;
    while (!inFlight && queue.length > 0) {
      const request = queue.shift() as Request;
      if (request.type === "next") {
        if (completed) request.resolve({ value: undefined, done: true });
        else {
          if (!started) start();
          inFlight = true;
          pump(request.resolve, request.reject);
        }
      } else if (request.type === "return") finish(request.value, request.resolve);
      else abort(request.value, request.reject);
    }
    draining = false;
  };

  /** Settle a `next` that is in flight with the next chunk. */
  const pump = (resolve: Request["resolve"], reject: Request["reject"]): void => {
    deliver(stream.destroyed ? null : stream.read(), resolve, reject);
  };

  /** Settle a `next` that is in flight: with `chunk`, the end, the error, or after the next `readable`. */
  const deliver = (chunk: Chunk, resolve: Request["resolve"], reject: Request["reject"]): void => {
    if (chunk === null && error === undefined) {
      void wait().then(() => pump(resolve, reject));
      return;
    }
    const then = (chunk as PromiseLike<unknown> | null | undefined)?.then;
    if (chunk !== null && typeof then === "function") {
      then.call(
        chunk,
        (value: unknown) => {
          inFlight = false;
          resolve({ value, done: false });
          drain();
        },
        (failure: unknown) => {
          inFlight = false;
          fail(failure, reject);
          drain();
        },
      );
      return;
    }
    inFlight = false;
    if (chunk !== null) resolve({ value: chunk, done: false });
    else if (error) fail(error, reject);
    else {
      finalize();
      resolve({ value: undefined, done: true });
    }
    drain();
  };

  const finish = (value: unknown, resolve: Request["resolve"]) => {
    if (!completed) {
      if (started) finalize();
      else completed = true;
    }
    resolve({ value, done: true });
  };

  const abort = (failure: unknown, reject: Request["reject"]) => {
    if (completed || !started) {
      completed = true;
      reject(failure);
    } else {
      fail(failure, reject);
    }
  };

  /** A promise of `run`, or of a request that waits for the one in flight. */
  const later = (type: Request["type"], value: unknown, run: (request: Request) => void) =>
    new Promise<IteratorResult<Chunk>>((resolve, reject) => {
      const request = { type, value, resolve, reject };
      if (inFlight) queue.push(request);
      else run(request);
    });

  return Object.assign(Object.create(AsyncIteratorPrototype), {
    stream,
    next(): Promise<IteratorResult<Chunk>> {
      if (inFlight || completed) {
        return later("next", undefined, (request) => request.resolve({ value: undefined, done: true }));
      }
      if (!started) start();
      const chunk = stream.destroyed ? null : stream.read();
      if (chunk !== null && typeof (chunk as PromiseLike<unknown> | undefined)?.then !== "function") {
        return Promise.resolve({ value: chunk, done: false });
      }
      inFlight = true;
      return new Promise((resolve, reject) => deliver(chunk, resolve, reject));
    },
    return(value?: unknown): Promise<IteratorResult<Chunk>> {
      return later("return", value, (request) => finish(value, request.resolve));
    },
    throw(failure?: unknown): Promise<IteratorResult<Chunk>> {
      return later("throw", failure, (request) => abort(failure, request.reject));
    },
  });
}

Object.defineProperties(Readable.prototype, {
  ...common,
  readable: {
    get(this: Reading) {
      const r = this._readableState;
      return Boolean(r) && r.readable !== false && !r.destroyed && !r.errorEmitted && !r.endEmitted;
    },
    set(this: Reading, value: boolean) {
      if (this._readableState) this._readableState.readable = Boolean(value);
    },
  },
  readableDidRead: {
    get(this: Reading) {
      return this._readableState.dataEmitted;
    },
  },
  readableAborted: {
    get(this: Reading) {
      const r = this._readableState;
      return Boolean(r.readable !== false && (r.destroyed || r.errored) && !r.endEmitted);
    },
  },
  readableHighWaterMark: {
    get(this: Reading) {
      return this._readableState.highWaterMark;
    },
  },
  readableBuffer: {
    get(this: Reading) {
      const state = this._readableState;
      return state ? state.buffer.slice(state.bufferIndex) : undefined;
    },
  },
  readableFlowing: {
    get(this: Reading) {
      return this._readableState.flowing;
    },
    set(this: Reading, value: boolean | null) {
      if (this._readableState) this._readableState.flowing = value;
    },
  },
  readableLength: {
    get(this: Reading) {
      return this._readableState.length;
    },
  },
  readableObjectMode: {
    get(this: Reading) {
      return this._readableState ? this._readableState.objectMode : false;
    },
  },
  readableEncoding: {
    get(this: Reading) {
      return this._readableState ? this._readableState.encoding : null;
    },
  },
  readableEnded: {
    get(this: Reading) {
      return this._readableState ? this._readableState.endEmitted : false;
    },
  },
});

/** A `Readable` in object mode of the items of `iterable`. A string or a buffer is one chunk. */
function from(iterable: unknown, options?: Options): Reading {
  const ReadableClass = Readable as unknown as new (options: Options) => Reading;
  if (typeof iterable === "string" || iterable instanceof Buffer) {
    return new ReadableClass({
      objectMode: true,
      ...options,
      read() {
        this.push(iterable);
        this.push(null);
      },
    });
  }
  let iterator: {
    next: () => IteratorResult<unknown> | Promise<IteratorResult<unknown>>;
    throw?: (error: unknown) => Promise<IteratorResult<unknown>> | IteratorResult<unknown>;
    return?: () => Promise<IteratorResult<unknown>> | IteratorResult<unknown>;
  };
  let isAsync: boolean;
  const source = iterable as {
    [Symbol.asyncIterator]?: () => AsyncIterator<unknown>;
    [Symbol.iterator]?: () => Iterator<unknown>;
  };
  const asyncIterator = source?.[Symbol.asyncIterator];
  const syncIterator = source?.[Symbol.iterator];
  if (typeof asyncIterator === "function") {
    isAsync = true;
    iterator = asyncIterator.call(source);
  } else if (typeof syncIterator === "function") {
    isAsync = false;
    iterator = syncIterator.call(source);
  } else {
    throw invalidArgType("iterable", "an instance of Iterable", iterable);
  }
  const readable = new ReadableClass({ objectMode: true, highWaterMark: 1, ...options });
  let reading = false;
  readable._read = () => {
    if (!reading) {
      reading = true;
      void next();
    }
  };
  const originalDestroy = readable._destroy;
  readable._destroy = function destroyFrom(this: Reading, error, callback) {
    originalDestroy.call(this, error, (destroyError) => {
      const combined = destroyError || error;
      close(combined).then(
        () => nextTick(callback, combined),
        (failure) => nextTick(callback, combined ?? failure),
      );
    });
  };
  async function close(error: Error | null): Promise<void> {
    if (error !== null && typeof iterator.throw === "function") {
      const result = await iterator.throw(error);
      await result.value;
      if (result.done) return;
    }
    if (typeof iterator.return === "function") await (await iterator.return()).value;
  }
  async function next(): Promise<void> {
    try {
      while (true) {
        const step = isAsync ? await iterator.next() : (iterator.next() as IteratorResult<unknown>);
        if (step.done) {
          readable.push(null);
          return;
        }
        let value = step.value;
        if (typeof (value as PromiseLike<unknown> | null)?.then === "function") value = await value;
        if (value === null) {
          reading = false;
          throw coded(TypeError, "ERR_STREAM_NULL_VALUES", "May not write null values to stream");
        }
        if (!readable.push(value)) {
          reading = false;
          return;
        }
      }
    } catch (error) {
      readable.destroy(error as Error);
    }
  }
  return readable;
}

/** A `Readable` of the values of `run(signal)`. */
function operate(run: (signal: AbortSignal) => AsyncIterable<unknown>, options?: { signal?: AbortSignal }): Reading {
  const controller = new AbortController();
  const outer = options?.signal;
  if (outer) {
    if (outer.aborted) controller.abort(outer.reason);
    else outer.addEventListener("abort", () => controller.abort(outer.reason), { once: true });
  }
  return from(run(controller.signal));
}

/** Throw the `AbortError` of `signal` when it aborted. */
function checkAborted(signal?: AbortSignal): void {
  if (signal?.aborted) throw abortError(signal);
}

readableProto.map = function map(this: Reading, fn: unknown, options?: { signal?: AbortSignal }) {
  validateFunction(fn, "fn");
  const stream = this;
  return operate(async function* (signal) {
    for await (const value of stream) {
      checkAborted(signal);
      yield await fn(value, { signal });
    }
  }, options);
};

readableProto.filter = function filter(this: Reading, fn: unknown, options?: { signal?: AbortSignal }) {
  validateFunction(fn, "fn");
  const stream = this;
  return operate(async function* (signal) {
    for await (const value of stream) {
      checkAborted(signal);
      if (await fn(value, { signal })) yield value;
    }
  }, options);
};

readableProto.flatMap = function flatMap(this: Reading, fn: unknown, options?: { signal?: AbortSignal }) {
  validateFunction(fn, "fn");
  const stream = this;
  return operate(async function* (signal) {
    for await (const value of stream) {
      checkAborted(signal);
      yield* (await fn(value, { signal })) as AsyncIterable<unknown>;
    }
  }, options);
};

/** The count of `take` and `drop`, as Node checks it. */
function countOf(number: unknown): number {
  const n = Number(number);
  if (Number.isNaN(n)) return 0;
  if (n < 0)
    throw coded(
      RangeError,
      "ERR_OUT_OF_RANGE",
      `The value of "number" is out of range. It must be >= 0. Received ${n}`,
    );
  return n;
}

readableProto.take = function take(this: Reading, number: unknown, options?: { signal?: AbortSignal }) {
  const n = countOf(number);
  const stream = this;
  return operate(async function* (signal) {
    let left = n;
    if (left <= 0) return;
    for await (const value of stream) {
      checkAborted(signal);
      yield value;
      if (--left <= 0) return;
    }
  }, options);
};

readableProto.drop = function drop(this: Reading, number: unknown, options?: { signal?: AbortSignal }) {
  const n = countOf(number);
  const stream = this;
  return operate(async function* (signal) {
    let left = n;
    for await (const value of stream) {
      checkAborted(signal);
      if (left-- <= 0) yield value;
    }
  }, options);
};

/** Call `step` with each value of `stream` until it gives a truthy value, and say whether it did. */
async function visit(
  stream: Reading,
  options: { signal?: AbortSignal } | undefined,
  step: (value: unknown) => unknown,
): Promise<boolean> {
  for await (const value of stream) {
    checkAborted(options?.signal);
    if (await step(value)) return true;
  }
  return false;
}

readableProto.forEach = async function forEach(this: Reading, fn: unknown, options?: { signal?: AbortSignal }) {
  validateFunction(fn, "fn");
  await visit(this, options, async (value) => {
    await fn(value, { signal: options?.signal });
  });
};

readableProto.toArray = async function toArray(this: Reading, options?: { signal?: AbortSignal }) {
  const result: unknown[] = [];
  await visit(this, options, (value) => {
    result.push(value);
  });
  return result;
};

readableProto.some = function some(this: Reading, fn: unknown, options?: { signal?: AbortSignal }) {
  validateFunction(fn, "fn");
  return visit(this, options, (value) => fn(value, { signal: options?.signal }));
};

readableProto.every = async function every(this: Reading, fn: unknown, options?: { signal?: AbortSignal }) {
  validateFunction(fn, "fn");
  return !(await visit(this, options, async (value) => !(await fn(value, { signal: options?.signal }))));
};

readableProto.find = async function find(this: Reading, fn: unknown, options?: { signal?: AbortSignal }) {
  validateFunction(fn, "fn");
  let found: unknown;
  await visit(this, options, async (value) => {
    if (!(await fn(value, { signal: options?.signal }))) return false;
    found = value;
    return true;
  });
  return found;
};

readableProto.reduce = async function reduce(this: Reading, reducer: unknown, ...rest: unknown[]) {
  validateFunction(reducer, "reducer");
  const options = rest[1] as { signal?: AbortSignal } | undefined;
  let hasInitial = rest.length > 0;
  let accumulator = rest[0];
  for await (const value of this) {
    checkAborted(options?.signal);
    if (hasInitial) accumulator = await reducer(accumulator, value, { signal: options?.signal });
    else {
      accumulator = value;
      hasInitial = true;
    }
  }
  if (!hasInitial) {
    throw coded(TypeError, "ERR_MISSING_ARGS", "Reduce of an empty stream requires an initial value");
  }
  return accumulator;
};

Object.assign(Readable, { from, ReadableState });

/** The function `Writable` of Node. `instanceof Writable` is also true for a `Duplex`. */
function Writable(this: Writing, options?: Options): Writing | undefined {
  if (!(this instanceof Writable)) return new (Writable as unknown as new (options?: Options) => Writing)(options);
  this._writableState = new WritableState(options, this, false);
  if (options) {
    if (typeof options.write === "function") this._write = options.write;
    if (typeof options.writev === "function") this._writev = options.writev;
    if (typeof options.destroy === "function") this._destroy = options.destroy;
    if (typeof options.final === "function") this._final = options.final;
    if (options.signal) bindSignal(this, options.signal);
  }
  Stream.call(this, options);
  return undefined;
}
Object.setPrototypeOf(Writable.prototype, Stream.prototype);
Object.setPrototypeOf(Writable, Stream);

Object.defineProperty(Writable, Symbol.hasInstance, {
  value(this: unknown, object: unknown): boolean {
    if (Function.prototype[Symbol.hasInstance].call(this, object)) return true;
    if (this !== Writable) return false;
    return (object as Loose | null)?._writableState instanceof WritableState;
  },
});

const writableProto = Writable.prototype as Record<string | symbol, unknown>;

writableProto._write = function _write(this: Writing, chunk: Chunk, encoding: string, callback: Callback): void {
  if (this._writev) this._writev([{ chunk, encoding, callback: nop }], callback);
  else throw notImplemented("_write()");
};
writableProto._writev = undefined;

writableProto.pipe = function pipe(this: Writing): void {
  errorOrDestroy(this, coded(Error, "ERR_STREAM_CANNOT_PIPE", "Cannot pipe, not readable"));
};
writableProto._destroy = destroyDefault;

/** Write `chunk`, or give the error of a write after the end or the destroy. */
function writeChunk(stream: Writing, chunk: Chunk, encoding: unknown, callback: unknown): boolean | Error {
  const state = stream._writableState;
  if (typeof encoding === "function") {
    callback = encoding;
    encoding = state.objectMode ? undefined : state.defaultEncoding;
  } else {
    if (!state.objectMode) {
      if (!encoding) encoding = state.defaultEncoding;
      else if (encoding !== "buffer" && encodingOf(encoding) === undefined) throw unknownEncoding(encoding);
    }
    if (typeof callback !== "function") callback = nop;
  }
  if (chunk === null) {
    throw coded(TypeError, "ERR_STREAM_NULL_VALUES", "May not write null values to stream");
  }
  if (!state.objectMode) {
    if (typeof chunk === "string") {
      if (state.decodeStrings !== false) {
        chunk = Buffer.from(chunk, encoding as never);
        encoding = "buffer";
      }
    } else if (ArrayBuffer.isView(chunk)) {
      chunk = toBuffer(chunk);
      encoding = "buffer";
    } else {
      throw invalidChunk(chunk);
    }
  }
  let error: Error | undefined;
  if (state.ending) error = coded(Error, "ERR_STREAM_WRITE_AFTER_END", "write after end");
  else if (state.destroyed) error = destroyedError("write");
  if (error) {
    nextTick(callback as Callback, error);
    errorOrDestroy(stream, error, true);
    return error;
  }
  state.pendingcb++;
  return writeOrBuffer(stream, state, chunk, encoding as string, callback as Callback);
}

function writeOrBuffer(
  stream: Writing,
  state: WritableState,
  chunk: Chunk,
  encoding: string,
  callback: Callback,
): boolean {
  const length = state.objectMode ? 1 : (chunk as { length: number }).length;
  state.length += length;
  if (state.writing || state.corked || state.errored || !state.constructed) {
    state.buffered.push({ chunk, encoding, callback });
    if (state.allBuffers && encoding !== "buffer") state.allBuffers = false;
    if (state.allNoop && callback !== nop) state.allNoop = false;
  } else {
    state.writelen = length;
    state.writecb = callback;
    state.writing = true;
    state.sync = true;
    stream._write(chunk, encoding, state.onwrite);
    state.sync = false;
  }
  const more = state.length < state.highWaterMark || state.length === 0;
  if (!more) state.needDrain = true;
  return more && !state.errored && !state.destroyed;
}

writableProto.write = function write(this: Writing, chunk: Chunk, encoding?: unknown, callback?: unknown): boolean {
  if (typeof encoding === "function") {
    callback = encoding;
    encoding = null;
  }
  return writeChunk(this, chunk, encoding, callback) === true;
};

function doWrite(
  stream: Writing,
  state: WritableState,
  writev: boolean,
  length: number,
  chunk: Chunk,
  encoding: string,
  callback: Callback,
): void {
  state.writelen = length;
  state.writecb = callback;
  state.writing = true;
  state.sync = true;
  if (state.destroyed) state.onwrite(destroyedError("write"));
  else if (writev) stream._writev?.(chunk as Pending[], state.onwrite);
  else stream._write(chunk, encoding, state.onwrite);
  state.sync = false;
}

function onwriteError(stream: Writing, state: WritableState, error: Error, callback: Callback): void {
  --state.pendingcb;
  callback(error);
  errorBuffer(state);
  errorOrDestroy(stream, error);
}

function onwrite(stream: Writing, error?: Error | null): void {
  const state = stream._writableState;
  const sync = state.sync;
  const callback = state.writecb;
  if (typeof callback !== "function") {
    errorOrDestroy(stream, multipleCallback());
    return;
  }
  state.writing = false;
  state.writecb = null;
  state.length -= state.writelen;
  state.writelen = 0;
  if (error) {
    if (!state.errored) state.errored = error;
    if (stream._readableState && !stream._readableState.errored) stream._readableState.errored = error;
    if (sync) nextTick(onwriteError, stream, state, error, callback);
    else onwriteError(stream, state, error, callback);
    return;
  }
  if (state.buffered.length > state.bufferedIndex) clearBuffer(stream, state);
  if (sync) {
    const needTick = (state.needDrain && state.length === 0) || state.destroyed || callback !== nop;
    const info = state.afterWriteTickInfo;
    if (callback === nop) {
      if (!state.afterWritePending && needTick) {
        state.afterWritePending = true;
        nextTick(afterWrite, stream, state, 1, callback);
      } else {
        state.pendingcb--;
        if (state.ending) finishMaybe(stream, state, true);
      }
    } else if (info !== null && info.cb === callback) info.count++;
    else if (needTick) {
      state.afterWriteTickInfo = { count: 1, cb: callback, stream, state };
      state.afterWritePending = true;
      nextTick(afterWriteTick, state.afterWriteTickInfo);
    } else {
      state.pendingcb--;
      if (state.ending) finishMaybe(stream, state, true);
    }
  } else {
    afterWrite(stream, state, 1, callback);
  }
}

function afterWriteTick(info: { count: number; cb: Callback; stream: Writing; state: WritableState }): void {
  info.state.afterWriteTickInfo = null;
  afterWrite(info.stream, info.state, info.count, info.cb);
}

function afterWrite(stream: Writing, state: WritableState, count: number, callback: Callback): void {
  state.afterWritePending = false;
  if (!state.ending && !stream.destroyed && state.length === 0 && state.needDrain) {
    state.needDrain = false;
    stream.emit("drain");
  }
  while (count-- > 0) {
    state.pendingcb--;
    callback(null);
  }
  if (state.destroyed) errorBuffer(state);
  if (state.ending) finishMaybe(stream, state, true);
}

/** Fail each buffered write and each callback of `end`, after a destroy. */
function errorBuffer(state: WritableState): void {
  if (state.writing) return;
  for (let n = state.bufferedIndex; n < state.buffered.length; ++n) {
    const pending = state.buffered[n] as Pending;
    state.length -= state.objectMode ? 1 : (pending.chunk as { length: number }).length;
    pending.callback(state.errored ?? destroyedError("write"));
  }
  for (const callback of state.onFinished.splice(0)) callback(state.errored ?? destroyedError("end"));
  state.buffered = [];
  state.bufferedIndex = 0;
  state.allBuffers = true;
  state.allNoop = true;
}

/** Write the buffered chunks: all at once with `_writev`, or else one by one. */
function clearBuffer(stream: Writing, state: WritableState): void {
  if (state.corked || state.bufferProcessing || state.destroyed || !state.constructed) return;
  const buffered = state.buffered;
  let i = state.bufferedIndex;
  const count = buffered.length - i;
  if (!count) return;
  state.bufferProcessing = true;
  if (count > 1 && stream._writev) {
    state.pendingcb -= count - 1;
    const start = i;
    const callback: Callback = state.allNoop
      ? nop
      : (error) => {
          for (let n = start; n < buffered.length; ++n) (buffered[n] as Pending).callback(error);
        };
    const chunks = (start === 0 ? buffered : buffered.slice(start)) as Pending[] & { allBuffers?: boolean };
    chunks.allBuffers = state.allBuffers;
    doWrite(stream, state, true, state.length, chunks, "", callback);
    state.buffered = [];
    state.bufferedIndex = 0;
    state.allBuffers = true;
    state.allNoop = true;
  } else {
    do {
      const pending = buffered[i] as Pending;
      buffered[i++] = null;
      const length = state.objectMode ? 1 : (pending.chunk as { length: number }).length;
      doWrite(stream, state, false, length, pending.chunk, pending.encoding, pending.callback);
    } while (i < buffered.length && !state.writing);
    if (i === buffered.length) {
      state.buffered = [];
      state.bufferedIndex = 0;
      state.allBuffers = true;
      state.allNoop = true;
    } else if (i > 256 && i * 2 >= buffered.length) {
      buffered.splice(0, i);
      state.bufferedIndex = 0;
    } else {
      state.bufferedIndex = i;
    }
  }
  state.bufferProcessing = false;
}

writableProto.cork = function cork(this: Writing): void {
  this._writableState.corked++;
};

writableProto.uncork = function uncork(this: Writing): void {
  const state = this._writableState;
  if (state.corked) {
    state.corked--;
    if (!state.writing) clearBuffer(this, state);
  }
};

writableProto.setDefaultEncoding = function setDefaultEncoding(this: Writing, encoding: unknown) {
  const normal = typeof encoding === "string" ? encodingOf(encoding) : undefined;
  if (normal === undefined) throw unknownEncoding(encoding);
  this._writableState.defaultEncoding = normal;
  return this;
};

writableProto.end = function end(this: Writing, chunk?: unknown, encoding?: unknown, callback?: unknown) {
  const state = this._writableState;
  if (typeof chunk === "function") {
    callback = chunk;
    chunk = null;
    encoding = null;
  } else if (typeof encoding === "function") {
    callback = encoding;
    encoding = null;
  }
  let error: Error | undefined;
  if (chunk !== null && chunk !== undefined) {
    const written = writeChunk(this, chunk, encoding, undefined);
    if (written instanceof Error) error = written;
  }
  if (state.corked) {
    state.corked = 1;
    (this as unknown as { uncork: () => void }).uncork();
  }
  if (error === undefined && !state.errored && !state.ending) {
    state.ending = true;
    finishMaybe(this, state, true);
    state.ended = true;
  } else if (error === undefined && state.finished) {
    error = coded(Error, "ERR_STREAM_ALREADY_FINISHED", "Cannot call end after a stream was finished");
  } else if (error === undefined && state.destroyed) {
    error = destroyedError("end");
  }
  if (typeof callback === "function") {
    if (error) nextTick(callback as Callback, error);
    else if (state.errored) nextTick(callback as Callback, state.errored);
    else if (state.finished) nextTick(callback as Callback, null);
    else state.onFinished.push(callback as Callback);
  }
  return this;
};

function needFinish(state: WritableState): boolean {
  return (
    state.ending &&
    !state.destroyed &&
    state.constructed &&
    state.length === 0 &&
    !state.errored &&
    state.buffered.length === 0 &&
    !state.finished &&
    !state.writing &&
    !state.errorEmitted &&
    !state.closeEmitted
  );
}

function callFinal(stream: Writing, state: WritableState): void {
  let called = false;
  const onFinal: Callback = (error) => {
    if (called) {
      errorOrDestroy(stream, error ?? multipleCallback());
      return;
    }
    called = true;
    state.pendingcb--;
    if (error) {
      for (const callback of state.onFinished.splice(0)) callback(error);
      errorOrDestroy(stream, error, state.sync);
    } else if (needFinish(state)) {
      state.prefinished = true;
      stream.emit("prefinish");
      state.pendingcb++;
      nextTick(finish, stream, state);
    }
  };
  state.sync = true;
  state.pendingcb++;
  try {
    stream._final?.(onFinal);
  } catch (error) {
    onFinal(error as Error);
  }
  state.sync = false;
}

function prefinish(stream: Writing, state: WritableState): void {
  if (state.prefinished || state.finalCalled) return;
  if (typeof stream._final === "function" && !state.destroyed) {
    state.finalCalled = true;
    callFinal(stream, state);
  } else {
    state.prefinished = true;
    stream.emit("prefinish");
  }
}

function finishMaybe(stream: Writing, state: WritableState, sync = false): void {
  if (!needFinish(state)) return;
  prefinish(stream, state);
  if (state.pendingcb !== 0) return;
  if (sync) {
    state.pendingcb++;
    nextTick(() => {
      if (needFinish(state)) finish(stream, state);
      else state.pendingcb--;
    });
  } else if (needFinish(state)) {
    state.pendingcb++;
    finish(stream, state);
  }
}

function finish(stream: Writing, state: WritableState): void {
  state.pendingcb--;
  state.finished = true;
  for (const callback of state.onFinished.splice(0)) callback(null);
  stream.emit("finish");
  if (state.autoDestroy) {
    const r = stream._readableState;
    if (!r || (r.autoDestroy && (r.endEmitted || r.readable === false))) stream.destroy();
  }
}

writableProto.destroy = function destroyWritable(this: Writing, error?: Error | null, callback?: Callback) {
  const state = this._writableState;
  if (!state.destroyed && (state.bufferedIndex < state.buffered.length || state.onFinished.length)) {
    nextTick(errorBuffer, state);
  }
  return destroy.call(this, error, callback) as Writing;
};

Object.defineProperties(Writable.prototype, {
  ...common,
  writable: {
    get(this: Writing) {
      const w = this._writableState;
      return Boolean(w) && w.writable !== false && !w.destroyed && !w.errored && !w.ending && !w.ended;
    },
    set(this: Writing, value: boolean) {
      if (this._writableState) this._writableState.writable = Boolean(value);
    },
  },
  writableFinished: {
    get(this: Writing) {
      return this._writableState ? this._writableState.finished : false;
    },
  },
  writableObjectMode: {
    get(this: Writing) {
      return this._writableState ? this._writableState.objectMode : false;
    },
  },
  writableBuffer: {
    get(this: Writing) {
      const state = this._writableState;
      return state ? (state.buffered.slice(state.bufferedIndex) as Pending[]) : [];
    },
  },
  writableEnded: {
    get(this: Writing) {
      return this._writableState ? this._writableState.ending : false;
    },
  },
  writableNeedDrain: {
    get(this: Writing) {
      const state = this._writableState;
      return state ? !state.destroyed && !state.ending && state.needDrain : false;
    },
  },
  writableHighWaterMark: {
    get(this: Writing) {
      return this._writableState?.highWaterMark;
    },
  },
  writableCorked: {
    get(this: Writing) {
      return this._writableState ? this._writableState.corked : 0;
    },
  },
  writableLength: {
    get(this: Writing) {
      return this._writableState?.length;
    },
  },
  writableAborted: {
    get(this: Writing) {
      const w = this._writableState;
      return Boolean(w.writable !== false && (w.destroyed || w.errored) && !w.finished);
    },
  },
});

Object.assign(Writable, { WritableState });

/** The function `Duplex` of Node: a `Readable` with the methods of a `Writable`. */
function Duplex(this: Reading & Writing, options?: Options): (Reading & Writing) | undefined {
  if (!(this instanceof Duplex))
    return new (Duplex as unknown as new (options?: Options) => Reading & Writing)(options);
  this._readableState = new ReadableState(options, true);
  this._writableState = new WritableState(options, this, true);
  if (options) {
    this.allowHalfOpen = options.allowHalfOpen !== false;
    if (options.readable === false) {
      this._readableState.readable = false;
      this._readableState.ended = true;
      this._readableState.endEmitted = true;
    }
    if (options.writable === false) {
      this._writableState.writable = false;
      this._writableState.ending = true;
      this._writableState.ended = true;
      this._writableState.finished = true;
    }
    if (typeof options.read === "function") this._read = options.read;
    if (typeof options.write === "function") this._write = options.write;
    if (typeof options.writev === "function") this._writev = options.writev;
    if (typeof options.destroy === "function") this._destroy = options.destroy;
    if (typeof options.final === "function") this._final = options.final;
    if (options.signal) bindSignal(this, options.signal);
  } else {
    this.allowHalfOpen = true;
  }
  Stream.call(this, options);
  return undefined;
}
Object.setPrototypeOf(Duplex.prototype, Readable.prototype);
Object.setPrototypeOf(Duplex, Readable);

for (const key of Reflect.ownKeys(Writable.prototype)) {
  if (key in Duplex.prototype) continue;
  Object.defineProperty(
    Duplex.prototype,
    key,
    Object.getOwnPropertyDescriptor(Writable.prototype, key) as PropertyDescriptor,
  );
}
Object.defineProperty(Duplex.prototype, "destroy", {
  value: writableProto.destroy,
  writable: true,
  configurable: true,
});

/** The function `Transform` of Node: a `Duplex` whose `_transform` turns each written chunk into readable data. */
function Transform(this: Transforming, options?: Options): Transforming | undefined {
  if (!(this instanceof Transform))
    return new (Transform as unknown as new (options?: Options) => Transforming)(options);
  const readableHighWaterMark = options ? highWaterMarkOf(options, "readableHighWaterMark", true, false) : null;
  if (options && readableHighWaterMark === 0) {
    options = {
      ...options,
      highWaterMark: null,
      readableHighWaterMark: 0,
      writableHighWaterMark: options.writableHighWaterMark || 0,
    };
  }
  Duplex.call(this, options);
  this._readableState.sync = false;
  this.pendingTransform = null;
  if (options) {
    if (typeof options.transform === "function") this._transform = options.transform;
    if (typeof options.flush === "function") this._flush = options.flush;
  }
  this.on("prefinish", transformPrefinish);
  return undefined;
}
Object.setPrototypeOf(Transform.prototype, Duplex.prototype);
Object.setPrototypeOf(Transform, Duplex);

/** End the readable side after `_flush`. */
function transformFinal(this: Transforming, callback?: Callback): void {
  if (typeof this._flush === "function" && !this.destroyed) {
    this._flush((error, data) => {
      if (error) {
        if (callback) callback(error);
        else this.destroy(error);
        return;
      }
      if (data !== null && data !== undefined) this.push(data);
      this.push(null);
      if (callback) callback();
    });
  } else {
    this.push(null);
    if (callback) callback();
  }
}

function transformPrefinish(this: Transforming): void {
  if (this._final !== transformFinal) transformFinal.call(this);
}

const transformProto = Transform.prototype as Record<string | symbol, unknown>;

transformProto._final = transformFinal;

transformProto._transform = function _transform(): void {
  throw notImplemented("_transform()");
};

transformProto._write = function _write(this: Transforming, chunk: Chunk, encoding: string, callback: Callback): void {
  const r = this._readableState;
  const w = this._writableState;
  const length = r.length;
  this._transform(chunk, encoding, (error, data) => {
    if (error) {
      callback(error);
      return;
    }
    if (data !== null && data !== undefined) this.push(data);
    if (r.ended) nextTick(callback);
    else if (w.ended || length === r.length || r.length < r.highWaterMark) callback();
    else this.pendingTransform = callback;
  });
};

transformProto._read = function _read(this: Transforming): void {
  const callback = this.pendingTransform;
  if (callback) {
    this.pendingTransform = null;
    callback();
  }
};

/** The function `PassThrough` of Node: a `Transform` that passes each chunk as it is. */
function PassThrough(this: Transforming, options?: Options): Transforming | undefined {
  if (!(this instanceof PassThrough)) {
    return new (PassThrough as unknown as new (options?: Options) => Transforming)(options);
  }
  Transform.call(this, options);
  return undefined;
}
Object.setPrototypeOf(PassThrough.prototype, Transform.prototype);
Object.setPrototypeOf(PassThrough, Transform);

(PassThrough.prototype as Transforming)._transform = (chunk, _encoding, callback) => callback(null, chunk);

function isNodeStream(value: unknown): value is Loose {
  const stream = value as Loose | null;
  return Boolean(
    stream &&
      (stream._readableState ||
        stream._writableState ||
        (typeof stream.write === "function" && typeof stream.on === "function") ||
        (typeof stream.pipe === "function" && typeof stream.on === "function")),
  );
}

function isReadableNodeStream(value: unknown, strict = false): value is Loose {
  const stream = value as Loose | null;
  return Boolean(
    stream &&
      typeof stream.pipe === "function" &&
      typeof stream.on === "function" &&
      (!strict || (typeof stream.pause === "function" && typeof stream.resume === "function")) &&
      (!stream._writableState || stream._readableState?.readable !== false) &&
      (!stream._writableState || stream._readableState),
  );
}

function isWritableNodeStream(value: unknown): value is Loose {
  const stream = value as Loose | null;
  return Boolean(
    stream &&
      typeof stream.write === "function" &&
      typeof stream.on === "function" &&
      (!stream._readableState || stream._writableState?.writable !== false),
  );
}

function isIterable(value: unknown, isAsync?: boolean): boolean {
  if (value === null || value === undefined) return false;
  const object = value as { [Symbol.asyncIterator]?: unknown; [Symbol.iterator]?: unknown };
  if (isAsync === true) return typeof object[Symbol.asyncIterator] === "function";
  if (isAsync === false) return typeof object[Symbol.iterator] === "function";
  return typeof object[Symbol.asyncIterator] === "function" || typeof object[Symbol.iterator] === "function";
}

/** Whether a stream was destroyed. */
export function isDestroyed(stream: unknown): boolean | null {
  if (!isNodeStream(stream)) return null;
  const state = stream._writableState ?? stream._readableState;
  return Boolean(stream.destroyed || state?.destroyed);
}

function isWritableEnded(stream: Loose): boolean | null {
  if (!isWritableNodeStream(stream)) return null;
  if (stream.writableEnded === true) return true;
  const state = stream._writableState;
  if (state?.errored) return false;
  return typeof state?.ended === "boolean" ? state.ended : null;
}

function isWritableFinished(stream: Loose, strict = true): boolean | null {
  if (!isWritableNodeStream(stream)) return null;
  if (stream.writableFinished === true) return true;
  const state = stream._writableState;
  if (state?.errored) return false;
  if (typeof state?.finished !== "boolean") return null;
  return Boolean(state.finished || (!strict && state.ended && state.length === 0));
}

function isReadableFinished(stream: Loose, strict = true): boolean | null {
  if (!isReadableNodeStream(stream)) return null;
  const state = stream._readableState;
  if (!state || state.errored) return false;
  if (typeof state.endEmitted !== "boolean") return null;
  return Boolean(state.endEmitted || (!strict && state.ended && state.length === 0));
}

function isFinished(stream: Loose): boolean | null {
  if (!isNodeStream(stream)) return null;
  if (isDestroyed(stream)) return true;
  if (isReadableNodeStream(stream) && stream.readable && !isReadableFinished(stream)) return false;
  if (isWritableNodeStream(stream) && stream.writable && !isWritableFinished(stream)) return false;
  return true;
}

/** Whether a stream can be read: `null` for a value that is no stream. */
export function isReadable(stream: unknown): boolean | null {
  const object = stream as Loose | null;
  if (typeof object?.readable !== "boolean") return null;
  if (isDestroyed(object)) return false;
  return isReadableNodeStream(object) && object.readable && !isReadableFinished(object);
}

/** Whether a stream can be written: `null` for a value that is no stream. */
export function isWritable(stream: unknown): boolean | null {
  const object = stream as Loose | null;
  if (typeof object?.writable !== "boolean") return null;
  if (isDestroyed(object)) return false;
  return isWritableNodeStream(object) && object.writable && !isWritableEnded(object);
}

/** Whether a stream emitted or holds an error. */
export function isErrored(stream: unknown): boolean {
  const object = stream as Loose | null;
  return Boolean(
    object &&
      (object.readableErrored ??
        object.writableErrored ??
        object._readableState?.errorEmitted ??
        object._writableState?.errorEmitted ??
        object._readableState?.errored ??
        object._writableState?.errored),
  );
}

/** Whether a stream was read from or aborted. */
export function isDisturbed(stream: unknown): boolean {
  const object = stream as Loose | null;
  return Boolean(object && (object.readableDidRead || object.readableAborted));
}

function isClosed(stream: Loose): boolean | null {
  if (!isNodeStream(stream)) return null;
  const w = stream._writableState;
  const r = stream._readableState;
  if (typeof w?.closed === "boolean" || typeof r?.closed === "boolean") return Boolean(w?.closed || r?.closed);
  return null;
}

function willEmitClose(stream: Loose): boolean | null {
  if (!isNodeStream(stream)) return null;
  const state = stream._writableState ?? stream._readableState;
  return Boolean(state?.autoDestroy && state.emitClose && state.closed === false);
}

function erroredOf(stream: Loose): Error | null {
  return (
    (stream.writableErrored as Error | undefined) ??
    stream._writableState?.errored ??
    (stream.readableErrored as Error | undefined) ??
    stream._readableState?.errored ??
    null
  );
}

export interface FinishedOptions {
  readable?: boolean;
  writable?: boolean;
  error?: boolean;
  signal?: AbortSignal;
  cleanup?: boolean;
}

/**
 * Call `callback` once when `stream` ends, finishes, fails, or closes early with `ERR_STREAM_PREMATURE_CLOSE`. It gives a
 * function that removes the listeners.
 */
function finished(stream: Loose, options: FinishedOptions | Callback, callback?: Callback): () => void {
  if (typeof options === "function") {
    callback = options;
    options = {};
  } else if (options === null || options === undefined) {
    options = {};
  } else if (typeof options !== "object") {
    throw invalidArgType("options", "of type object", options);
  }
  validateFunction(callback, "callback");
  const settings = options;
  let done = false;
  let call = callback as (this: unknown, error?: Error | null) => void;
  const once = (error?: Error | null) => {
    if (done) return;
    done = true;
    call.call(stream, error);
  };
  if (!isNodeStream(stream))
    throw invalidArgType("stream", "an instance of ReadableStream, WritableStream, or Stream", stream);

  const readable = settings.readable ?? isReadableNodeStream(stream);
  const writable = settings.writable ?? isWritableNodeStream(stream);
  const w = stream._writableState;
  const r = stream._readableState;
  let emitsClose =
    willEmitClose(stream) && isReadableNodeStream(stream) === readable && isWritableNodeStream(stream) === writable;
  let writableFinished = isWritableFinished(stream, false);
  let readableFinished = isReadableFinished(stream, false);
  const closedNow = isClosed(stream);
  const erroredNow = (): Error | null => erroredOf(stream);
  const onCloseError = (): Error | null => {
    const errored = erroredNow();
    if (errored) return errored;
    if (readable && !readableFinished && isReadableNodeStream(stream, true) && !isReadableFinished(stream, false))
      return prematureClose();
    if (writable && !writableFinished && !isWritableFinished(stream, false)) return prematureClose();
    return null;
  };
  let immediate: Error | null | undefined;
  if (closedNow) immediate = onCloseError();
  else if (w?.errorEmitted || r?.errorEmitted) {
    if (!emitsClose) immediate = erroredNow();
  } else if (
    !readable &&
    (!emitsClose || isReadable(stream)) &&
    (writableFinished || isWritable(stream) === false) &&
    (w === undefined || w.pendingcb === 0)
  ) {
    immediate = erroredNow();
  } else if (!writable && (!emitsClose || isWritable(stream)) && (readableFinished || isReadable(stream) === false)) {
    immediate = erroredNow();
  }
  if (immediate !== undefined) {
    let live = true;
    if (settings.error !== false) stream.on("error", nop);
    nextTick(() => {
      if (live) call.call(stream, immediate ?? undefined);
    });
    return () => {
      live = false;
      if (settings.error !== false) stream.removeListener("error", nop);
    };
  }
  let closed = false;

  const onlegacyfinish = () => {
    if (!stream.writable) onfinish();
  };
  const onfinish = () => {
    writableFinished = true;
    if (stream.destroyed) emitsClose = false;
    if (emitsClose && (!stream.readable || readable)) return;
    if (!readable || readableFinished) once();
  };
  const onend = () => {
    readableFinished = true;
    if (stream.destroyed) emitsClose = false;
    if (emitsClose && (!stream.writable || writable)) return;
    if (!writable || writableFinished) once();
  };
  const onerror = (error: Error) => once(error);
  const onclose = () => {
    closed = true;
    once(onCloseError() ?? undefined);
  };

  if (writable && !w) {
    stream.on("end", onlegacyfinish);
    stream.on("close", onlegacyfinish);
  }
  stream.on("end", onend);
  stream.on("finish", onfinish);
  if (settings.error !== false) stream.on("error", onerror);
  stream.on("close", onclose);

  const cleanup = () => {
    call = nop;
    stream.removeListener("end", onlegacyfinish);
    stream.removeListener("close", onlegacyfinish);
    stream.removeListener("end", onend);
    stream.removeListener("finish", onfinish);
    stream.removeListener("error", onerror);
    stream.removeListener("close", onclose);
  };

  const signal = settings.signal;
  if (signal && !closed) {
    const abort = () => {
      const end = call;
      cleanup();
      end.call(stream, abortError(signal));
    };
    if (signal.aborted) nextTick(abort);
    else {
      signal.addEventListener("abort", abort, { once: true });
      const end = call;
      call = function (this: unknown, error?: Error | null) {
        signal.removeEventListener("abort", abort);
        end.call(this, error);
      };
    }
  }
  return cleanup;
}

type Stage = unknown;

/** The `end` and `signal` of the promise form, when the last argument is no stream. */
interface PipelineOptions {
  end?: boolean;
  signal?: AbortSignal;
}

/** Pipe `streams` into each other, destroy them all on an error, and call `callback` once at the end. */
function pipeline(...args: unknown[]): Loose {
  const callback = args.pop();
  validateFunction(callback, "streams[stream.length - 1]");
  return pipelineOf(args, callback as (error?: Error | null, value?: unknown) => void, {});
}

function pipelineOf(
  stages: Stage[],
  callback: (error?: Error | null, value?: unknown) => void,
  options: PipelineOptions,
): Loose {
  if (stages.length === 1 && Array.isArray(stages[0])) stages = stages[0];
  if (stages.length < 2) throw coded(TypeError, "ERR_MISSING_ARGS", 'The "streams" argument must be specified');
  const controller = new AbortController();
  const signal = controller.signal;
  const outer = options.signal;
  const destroys: ((error?: Error | null) => void)[] = [];
  let error: Error | undefined;
  let finishCount = 0;
  let value: unknown;
  let ended = false;

  const finishImpl = (failure: Error | null | undefined, final: boolean) => {
    if (
      failure &&
      (!error ||
        (error as Error & { code?: string }).code === "ERR_STREAM_PREMATURE_CLOSE" ||
        error.name === "AbortError")
    ) {
      error = failure;
    }
    if (!error && !final) return;
    while (destroys.length) (destroys.shift() as (error?: Error | null) => void)(error);
    outer?.removeEventListener("abort", abort);
    controller.abort();
    if (final && !ended) {
      ended = true;
      nextTick(callback, error, value);
    }
  };
  const finish = (failure?: Error | null) => finishImpl(failure, --finishCount === 0);
  const abort = () => finishImpl(abortError(outer), false);
  if (outer?.aborted) nextTick(abort);
  else outer?.addEventListener("abort", abort, { once: true });

  let current: unknown;
  for (let i = 0; i < stages.length; i++) {
    const stage = stages[i];
    const reading = i < stages.length - 1;
    const writing = i > 0;
    const end = reading || options.end !== false;
    const next = stages[i + 1] as Loose | undefined;
    if (isNodeStream(stage) && (next?.closed || next?.destroyed)) {
      throw coded(Error, "ERR_STREAM_UNABLE_TO_PIPE", "Cannot pipe to a closed or destroyed stream");
    }
    if (isNodeStream(stage)) {
      if (end) {
        stage.on("error", (failure: Error & { code?: string }) => {
          if (failure && failure.name !== "AbortError" && failure.code !== "ERR_STREAM_PREMATURE_CLOSE")
            finish(failure);
        });
      }
      destroys.push(destroyOf(stage, reading, writing));
    }
    if (i === 0) {
      if (typeof stage === "function") {
        current = stage({ signal });
        if (!isIterable(current)) throw invalidReturn("Iterable, AsyncIterable or Stream", "source", current);
      } else if (isIterable(stage) || isReadableNodeStream(stage)) {
        current = stage;
      } else {
        throw invalidArgType("source", "of type Iterable, AsyncIterable or Stream", stage);
      }
    } else if (typeof stage === "function") {
      current = stage(
        isReadableNodeStream(current) ? (current as unknown as Reading)[Symbol.asyncIterator]() : current,
        {
          signal,
        },
      );
      if (reading) {
        if (!isIterable(current, true)) throw invalidReturn("AsyncIterable", `transform[${i - 1}]`, current);
      } else {
        const pass = new (PassThrough as unknown as new (options: Options) => Transforming)({ objectMode: true });
        const then = (current as PromiseLike<unknown> | null)?.then;
        if (typeof then === "function") {
          finishCount++;
          then.call(
            current,
            (result: unknown) => {
              value = result;
              if (result !== null && result !== undefined) pass.write(result);
              if (end) pass.end();
              nextTick(finish);
            },
            (failure: Error) => {
              pass.destroy(failure);
              nextTick(finish, failure);
            },
          );
        } else if (isIterable(current, true)) {
          finishCount++;
          void pump(current as AsyncIterable<unknown>, pass as unknown as Loose, finish, end);
        } else {
          throw invalidReturn("AsyncIterable or Promise", "destination", current);
        }
        current = pass;
        destroys.push(destroyOf(pass as unknown as Loose, false, true));
      }
    } else if (isNodeStream(stage)) {
      if (isReadableNodeStream(current)) {
        finishCount += 2;
        pipeStage(current as Loose, stage, finish, finishImpl, end);
      } else if (isIterable(current)) {
        finishCount++;
        void pump(current as AsyncIterable<unknown>, stage, finish, end);
      } else {
        throw invalidArgType(
          "val",
          "of type Readable, Iterable, AsyncIterable, ReadableStream, or TransformStream",
          current,
        );
      }
      current = stage;
    } else {
      throw invalidArgType(`streams[${i}]`, "of type Stream or function", stage);
    }
  }
  return current as Loose;
}

function invalidReturn(expected: string, name: string, value: unknown): TypeError {
  const type =
    value === null
      ? "null"
      : typeof value === "object"
        ? `an instance of ${(value as object).constructor?.name}`
        : `type ${typeof value}`;
  return coded(
    TypeError,
    "ERR_INVALID_RETURN_VALUE",
    `Expected ${expected} to be returned from the "${name}" function but got ${type}.`,
  );
}

/** The destroy of `stream` for `pipeline`: it does nothing once the stream ended without an error. */
function destroyOf(stream: Loose, reading: boolean, writing: boolean): (error?: Error | null) => void {
  let done = false;
  stream.on("close", () => {
    done = true;
  });
  finished(stream, { readable: reading, writable: writing }, (error) => {
    done = !error;
  });
  return (error) => {
    if (done) return;
    done = true;
    destroyer(stream, error || destroyedError("pipe"));
  };
}

/** Pipe `source` into `destination` for `pipeline`, and count the stage done when `destination` finishes. */
function pipeStage(
  source: Loose,
  destination: Loose,
  finish: (error?: Error | null) => void,
  fail: (error: Error | null | undefined, final: boolean) => void,
  end: boolean,
): void {
  let ended = false;
  destination.on("close", () => {
    if (!ended) fail(prematureClose(), false);
  });
  (source.pipe as (dest: Loose, options: { end: boolean }) => void)(destination, { end: false });
  if (end) {
    const endDestination = () => {
      ended = true;
      (destination.end as () => void)();
    };
    if (isReadableFinished(source)) nextTick(endDestination);
    else source.once("end", endDestination);
  } else {
    finish();
  }
  finished(source, { readable: true, writable: false }, (error) => {
    const state = source._readableState;
    if (
      (error as (Error & { code?: string }) | null | undefined)?.code === "ERR_STREAM_PREMATURE_CLOSE" &&
      state?.ended &&
      !state.errored &&
      !state.errorEmitted
    ) {
      source.once("end", finish).once("error", finish);
    } else {
      finish(error);
    }
  });
  finished(destination, { readable: false, writable: true }, finish);
}

/** Write the values of `iterable` into `writable` with backpressure, then end it when `end`. */
async function pump(
  iterable: AsyncIterable<unknown> | Iterable<unknown>,
  writable: Loose,
  finish: (error?: Error | null) => void,
  end: boolean,
): Promise<void> {
  let error: Error | null | undefined;
  let wake = nop;
  const resume = (failure?: Error | null) => {
    if (failure) error = failure;
    const callback = wake;
    wake = nop;
    callback();
  };
  const wait = () =>
    new Promise<void>((resolve, reject) => {
      if (error) reject(error);
      else
        wake = () => {
          if (error) reject(error);
          else resolve();
        };
    });
  writable.on("drain", resume);
  const cleanup = finished(writable, { readable: false }, resume);
  try {
    if (writable.writableNeedDrain) await wait();
    for await (const chunk of iterable) {
      if (!(writable.write as (chunk: unknown) => boolean)(chunk)) await wait();
    }
    if (end) {
      (writable.end as () => void)();
      await wait();
    }
    finish();
  } catch (failure) {
    finish(error !== failure ? (error ?? (failure as Error)) : (failure as Error));
  } finally {
    cleanup();
    writable.off("drain", resume);
  }
}

/** The promise forms of `pipeline` and `finished`, as `node:stream/promises` gives them. */
export const promises: {
  pipeline: (source: PipelineSource, ...rest: (PipelineStage | PipelineOptions)[]) => Promise<unknown>;
  finished: (stream: ReadableStream | WritableStream, options?: FinishedOptions) => Promise<void>;
} = {
  pipeline(...stages: unknown[]): Promise<unknown> {
    let options: PipelineOptions = {};
    const last = stages.at(-1);
    if (last !== null && typeof last === "object" && !isNodeStream(last) && !isIterable(last)) {
      options = stages.pop() as PipelineOptions;
    }
    return new Promise((resolve, reject) => {
      pipelineOf(stages, (error, value) => (error ? reject(error) : resolve(value)), options);
    });
  },
  finished(stream: unknown, options?: FinishedOptions): Promise<void> {
    return new Promise((resolve, reject) => {
      const cleanup = finished(stream as Loose, options ?? {}, (error) => {
        if (options?.cleanup) cleanup();
        if (error) reject(error);
        else resolve();
      });
    });
  },
};

/** Destroy `stream` when `signal` aborts, and give the stream. */
export function addAbortSignal<T>(signal: AbortSignal, stream: T): T {
  if (!(signal instanceof Signal)) throw invalidArgType("signal", "an instance of AbortSignal", signal);
  if (!isNodeStream(stream))
    throw invalidArgType("stream", "an instance of ReadableStream, WritableStream, or Stream", stream);
  bindSignal(stream as unknown as Streaming, signal);
  return stream;
}

export type ReadableOptions = Options;
export type WritableOptions = Options;
export type DuplexOptions = Options;
export type TransformOptions = Options;

export interface Stream extends Streaming {
  pipe: <T extends WritableStream>(dest: T, options?: { end?: boolean }) => T;
}

interface SignalOptions {
  signal?: AbortSignal;
}

type Operator = (chunk: Chunk, options: SignalOptions) => unknown;

export interface Readable extends Reading {
  readonly readableEncoding: string | null;
  wrap: (stream: ReadableStream) => this;
  iterator: (options?: { destroyOnReturn?: boolean }) => AsyncIterableIterator<Chunk>;
  [Symbol.asyncIterator]: () => AsyncIterableIterator<Chunk>;
  map: (fn: Operator, options?: SignalOptions) => Readable;
  filter: (fn: Operator, options?: SignalOptions) => Readable;
  flatMap: (fn: Operator, options?: SignalOptions) => Readable;
  take: (limit: number, options?: SignalOptions) => Readable;
  drop: (limit: number, options?: SignalOptions) => Readable;
  forEach: (fn: Operator, options?: SignalOptions) => Promise<void>;
  toArray: (options?: SignalOptions) => Promise<Chunk[]>;
  some: (fn: Operator, options?: SignalOptions) => Promise<boolean>;
  every: (fn: Operator, options?: SignalOptions) => Promise<boolean>;
  find: (fn: Operator, options?: SignalOptions) => Promise<Chunk>;
  reduce: (
    fn: (previous: Chunk, chunk: Chunk, options: SignalOptions) => unknown,
    initial?: unknown,
    options?: SignalOptions,
  ) => Promise<Chunk>;
  pipe: <T extends WritableStream>(dest: T, options?: { end?: boolean }) => T;
  setEncoding: (encoding: string) => this;
  isPaused: () => boolean;
  unshift: (chunk: Chunk, encoding?: string) => void;
  readonly readableEnded: boolean;
  readableFlowing: boolean | null;
  readonly readableHighWaterMark: number;
  readonly readableLength: number;
  readonly readableObjectMode: boolean;
  readonly readableAborted: boolean;
  readonly readableDidRead: boolean;
  readonly closed: boolean;
  readonly errored: Error | null;
}

export interface Writable extends Writing {
  cork: () => void;
  uncork: () => void;
  setDefaultEncoding: (encoding: string) => this;
  readonly writableEnded: boolean;
  readonly writableFinished: boolean;
  readonly writableHighWaterMark: number;
  readonly writableLength: number;
  readonly writableObjectMode: boolean;
  readonly writableCorked: number;
  readonly writableAborted: boolean;
  readonly closed: boolean;
  readonly errored: Error | null;
}

export type Duplex = Readable &
  Writable & {
    allowHalfOpen: boolean;
  };

export type Transform = Duplex & {
  // biome-ignore lint/style/useConsistentMethodSignatures: subclasses override this prototype method.
  _transform(chunk: Chunk, encoding: string, callback: TransformCallback): void;
  // biome-ignore lint/style/useConsistentMethodSignatures: subclasses override this prototype method.
  _flush?(callback: TransformCallback): void;
};

export type PassThrough = Transform;

interface StreamCtor<T, O = Options> {
  new (options?: O): T;
  (this: unknown, options?: O): void;
  readonly prototype: T;
}

Object.assign(Stream, {
  Stream,
  Readable,
  Writable,
  Duplex,
  Transform,
  PassThrough,
  pipeline,
  finished,
  promises,
  addAbortSignal,
  getDefaultHighWaterMark,
  setDefaultHighWaterMark,
  isDestroyed,
  isDisturbed,
  isErrored,
  isReadable,
  isWritable,
  _isUint8Array: (value: unknown) => value instanceof Uint8Array,
  _uint8ArrayToBuffer: toBuffer,
});

export type ReadableStream = Pick<
  Readable,
  | keyof EventEmitter
  | "readable"
  | "read"
  | "setEncoding"
  | "pause"
  | "resume"
  | "isPaused"
  | "pipe"
  | "unpipe"
  | "unshift"
  | "wrap"
  | typeof Symbol.asyncIterator
>;
export type WritableStream = Pick<Writable, keyof EventEmitter | "writable" | "write" | "end">;

type PipelineSource = ReadableStream | Iterable<Chunk> | AsyncIterable<Chunk> | ((options: SignalOptions) => unknown);
type PipelineStage = WritableStream | ((source: AsyncIterable<Chunk>, options: SignalOptions) => unknown);
type PipelineCallback = (error: Error | null, value?: unknown) => void;

const exportedFinished = finished as unknown as {
  (stream: ReadableStream | WritableStream, callback: Callback): () => void;
  (stream: ReadableStream | WritableStream, options: FinishedOptions, callback: Callback): () => void;
};
const exportedPipeline = pipeline as unknown as (
  source: PipelineSource,
  ...rest: (PipelineStage | PipelineCallback)[]
) => Stream;

const ExportedReadable = Readable as unknown as StreamCtor<Readable, ReadableOptions> & {
  from: (iterable: Iterable<Chunk> | AsyncIterable<Chunk>, options?: ReadableOptions) => Readable;
};
const ExportedWritable = Writable as unknown as StreamCtor<Writable, WritableOptions>;
const ExportedDuplex = Duplex as unknown as StreamCtor<Duplex, DuplexOptions>;
const ExportedTransform = Transform as unknown as StreamCtor<Transform, TransformOptions>;
const ExportedPassThrough = PassThrough as unknown as StreamCtor<PassThrough, TransformOptions>;
const exported = Stream as unknown as StreamCtor<Stream> & {
  Stream: StreamCtor<Stream>;
  Readable: typeof ExportedReadable;
  Writable: typeof ExportedWritable;
  Duplex: typeof ExportedDuplex;
  Transform: typeof ExportedTransform;
  PassThrough: typeof ExportedPassThrough;
  pipeline: typeof exportedPipeline;
  finished: typeof exportedFinished;
  promises: typeof promises;
  addAbortSignal: typeof addAbortSignal;
  getDefaultHighWaterMark: typeof getDefaultHighWaterMark;
  setDefaultHighWaterMark: typeof setDefaultHighWaterMark;
  isDestroyed: typeof isDestroyed;
  isDisturbed: typeof isDisturbed;
  isErrored: typeof isErrored;
  isReadable: typeof isReadable;
  isWritable: typeof isWritable;
};

export {
  ExportedDuplex as Duplex,
  ExportedPassThrough as PassThrough,
  ExportedReadable as Readable,
  ExportedTransform as Transform,
  ExportedWritable as Writable,
  exported as Stream,
  exportedFinished as finished,
  exportedPipeline as pipeline,
};
export default exported;
