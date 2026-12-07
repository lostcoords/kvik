/**
 * The streams of Node. The classes are functions, as in Node: a CommonJS package can call `Readable.call(this)`. A
 * `Readable` buffers up to its `highWaterMark` and reads more when a consumer takes data; `write` of a `Writable` gives
 * `false` past its `highWaterMark`, and `"drain"` follows once the buffer empties. `instanceof Writable` is also true
 * for a `Duplex`.
 */
declare module "node:stream" {
  import { EventEmitter } from "node:events";

  // biome-ignore lint/suspicious/noExplicitAny: a chunk is any value in object mode, as in the types of Node.
  type Chunk = any;
  type Callback = (error?: Error | null) => void;
  type TransformCallback = (error?: Error | null, data?: Chunk) => void;

  interface Signal {
    signal?: AbortSignal;
  }

  interface StreamOptions<T> {
    highWaterMark?: number;
    objectMode?: boolean;
    emitClose?: boolean;
    autoDestroy?: boolean;
    signal?: AbortSignal;
    destroy?: (this: T, error: Error | null, callback: Callback) => void;
  }

  export interface ReadableOptions<T = Readable> extends StreamOptions<T> {
    encoding?: string;
    read?: (this: T, size: number) => void;
  }

  export interface WritableOptions<T = Writable> extends StreamOptions<T> {
    decodeStrings?: boolean;
    defaultEncoding?: string;
    write?: (this: T, chunk: Chunk, encoding: string, callback: Callback) => void;
    writev?: (this: T, chunks: { chunk: Chunk; encoding: string }[], callback: Callback) => void;
    final?: (this: T, callback: Callback) => void;
  }

  export interface DuplexOptions<T = Duplex> extends ReadableOptions<T>, WritableOptions<T> {
    allowHalfOpen?: boolean;
    readable?: boolean;
    writable?: boolean;
    readableObjectMode?: boolean;
    writableObjectMode?: boolean;
    readableHighWaterMark?: number;
    writableHighWaterMark?: number;
  }

  export interface TransformOptions<T = Transform> extends DuplexOptions<T> {
    transform?: (this: T, chunk: Chunk, encoding: string, callback: TransformCallback) => void;
    flush?: (this: T, callback: TransformCallback) => void;
  }

  /** The base of the streams: an `EventEmitter` with the legacy `pipe`. */
  export class Stream extends EventEmitter {
    constructor(options?: object);
    pipe<T extends NodeJS.WritableStream>(destination: T, options?: { end?: boolean }): T;
  }

  /** A source of data that a consumer reads, pipes, or iterates. */
  export class Readable extends Stream implements NodeJS.ReadableStream, AsyncIterable<Chunk> {
    constructor(options?: ReadableOptions);
    /** A `Readable` in object mode of the items of an iterable. A string or a buffer is one chunk. */
    static from(iterable: Iterable<unknown> | AsyncIterable<unknown>, options?: ReadableOptions): Readable;
    readable: boolean;
    readonly readableAborted: boolean;
    readonly readableDidRead: boolean;
    readonly readableEncoding: string | null;
    readonly readableEnded: boolean;
    readableFlowing: boolean | null;
    readonly readableHighWaterMark: number;
    readonly readableLength: number;
    readonly readableObjectMode: boolean;
    destroyed: boolean;
    readonly closed: boolean;
    readonly errored: Error | null;
    _read(size: number): void;
    /** Take `size` bytes, or the whole buffer, or one object in object mode; `null` when not enough is buffered. */
    read(size?: number): Chunk;
    setEncoding(encoding: string): this;
    pause(): this;
    resume(): this;
    isPaused(): boolean;
    unpipe(destination?: NodeJS.WritableStream): this;
    unshift(chunk: Chunk, encoding?: string): void;
    wrap(stream: NodeJS.ReadableStream): this;
    /** Buffer `chunk`, or end the stream for `null`; `false` once the buffer reaches the `highWaterMark`. */
    push(chunk: Chunk, encoding?: string): boolean;
    iterator(options?: { destroyOnReturn?: boolean }): AsyncIterableIterator<Chunk>;
    map(fn: (data: Chunk, options: Signal) => unknown, options?: Signal): Readable;
    filter(fn: (data: Chunk, options: Signal) => unknown, options?: Signal): Readable;
    flatMap(fn: (data: Chunk, options: Signal) => unknown, options?: Signal): Readable;
    take(limit: number, options?: Signal): Readable;
    drop(limit: number, options?: Signal): Readable;
    forEach(fn: (data: Chunk, options: Signal) => unknown, options?: Signal): Promise<void>;
    toArray(options?: Signal): Promise<Chunk[]>;
    some(fn: (data: Chunk, options: Signal) => unknown, options?: Signal): Promise<boolean>;
    every(fn: (data: Chunk, options: Signal) => unknown, options?: Signal): Promise<boolean>;
    find(fn: (data: Chunk, options: Signal) => unknown, options?: Signal): Promise<Chunk>;
    reduce(
      fn: (previous: Chunk, data: Chunk, options: Signal) => unknown,
      initial?: unknown,
      options?: Signal,
    ): Promise<Chunk>;
    _destroy(error: Error | null, callback: Callback): void;
    destroy(error?: Error): this;
    [Symbol.asyncIterator](): AsyncIterableIterator<Chunk>;
  }

  /** A destination of data. */
  export class Writable extends Stream implements NodeJS.WritableStream {
    constructor(options?: WritableOptions);
    writable: boolean;
    readonly writableAborted: boolean;
    readonly writableEnded: boolean;
    readonly writableFinished: boolean;
    readonly writableHighWaterMark: number;
    readonly writableLength: number;
    readonly writableObjectMode: boolean;
    readonly writableCorked: number;
    readonly writableNeedDrain: boolean;
    destroyed: boolean;
    readonly closed: boolean;
    readonly errored: Error | null;
    _write(chunk: Chunk, encoding: string, callback: Callback): void;
    _writev?(chunks: { chunk: Chunk; encoding: string }[], callback: Callback): void;
    _final?(callback: Callback): void;
    _destroy(error: Error | null, callback: Callback): void;
    /** Write `chunk`; `false` once the buffer reaches the `highWaterMark`, and `"drain"` follows. */
    write(chunk: Chunk, encoding?: string | Callback, callback?: Callback): boolean;
    setDefaultEncoding(encoding: string): this;
    end(chunk?: Chunk, encoding?: string | (() => void), callback?: () => void): this;
    cork(): void;
    uncork(): void;
    destroy(error?: Error): this;
  }

  /** A stream with a readable and a writable side. */
  export class Duplex extends Readable implements NodeJS.WritableStream {
    constructor(options?: DuplexOptions);
    allowHalfOpen: boolean;
    writable: boolean;
    readonly writableAborted: boolean;
    readonly writableEnded: boolean;
    readonly writableFinished: boolean;
    readonly writableHighWaterMark: number;
    readonly writableLength: number;
    readonly writableObjectMode: boolean;
    readonly writableCorked: number;
    readonly writableNeedDrain: boolean;
    _write(chunk: Chunk, encoding: string, callback: Callback): void;
    _writev?(chunks: { chunk: Chunk; encoding: string }[], callback: Callback): void;
    _final(callback: Callback): void;
    write(chunk: Chunk, encoding?: string | Callback, callback?: Callback): boolean;
    setDefaultEncoding(encoding: string): this;
    end(chunk?: Chunk, encoding?: string | (() => void), callback?: () => void): this;
    cork(): void;
    uncork(): void;
  }

  /** A `Duplex` whose `_transform` turns each written chunk into readable data. */
  export class Transform extends Duplex {
    constructor(options?: TransformOptions);
    _transform(chunk: Chunk, encoding: string, callback: TransformCallback): void;
    _flush(callback: TransformCallback): void;
  }

  /** A `Transform` that passes each chunk as it is. */
  export class PassThrough extends Transform {}

  export interface FinishedOptions extends Signal {
    error?: boolean;
    readable?: boolean;
    writable?: boolean;
  }

  type Source = Iterable<unknown> | AsyncIterable<unknown> | NodeJS.ReadableStream | ((options: Signal) => unknown);
  type Stage =
    | NodeJS.ReadWriteStream
    | NodeJS.WritableStream
    | ((source: AsyncIterable<Chunk>, options: Signal) => unknown);

  /**
   * Call `callback` once when `stream` ends, finishes, fails, or closes before its end with
   * `ERR_STREAM_PREMATURE_CLOSE`. It gives a function that removes the listeners.
   */
  export function finished(stream: NodeJS.ReadableStream | NodeJS.WritableStream, callback: Callback): () => void;
  export function finished(
    stream: NodeJS.ReadableStream | NodeJS.WritableStream,
    options: FinishedOptions,
    callback: Callback,
  ): () => void;

  /** Pipe each stream into the next, destroy them all on an error, and call the last argument once at the end. */
  export function pipeline(
    source: Source,
    ...rest: (Stage | ((error: Error | null, value?: unknown) => void))[]
  ): Stream;

  /** Destroy `stream` with an `AbortError` when `signal` aborts. */
  export function addAbortSignal<T extends Stream>(signal: AbortSignal, stream: T): T;
  /** The default `highWaterMark`: 65536 bytes, or 16 objects. */
  export function getDefaultHighWaterMark(objectMode: boolean): number;
  export function setDefaultHighWaterMark(objectMode: boolean, value: number): void;
  export function isDestroyed(stream: unknown): boolean | null;
  export function isDisturbed(stream: unknown): boolean;
  export function isErrored(stream: unknown): boolean;
  export function isReadable(stream: unknown): boolean | null;
  export function isWritable(stream: unknown): boolean | null;

  export const promises: {
    pipeline: (source: Source, ...rest: (Stage | { end?: boolean; signal?: AbortSignal })[]) => Promise<unknown>;
    finished: (
      stream: NodeJS.ReadableStream | NodeJS.WritableStream,
      options?: FinishedOptions & { cleanup?: boolean },
    ) => Promise<void>;
  };

  const stream: typeof Stream & {
    Stream: typeof Stream;
    Readable: typeof Readable;
    Writable: typeof Writable;
    Duplex: typeof Duplex;
    Transform: typeof Transform;
    PassThrough: typeof PassThrough;
    finished: typeof finished;
    pipeline: typeof pipeline;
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
  export default stream;
}

/** The promise forms of `pipeline` and `finished`. */
declare module "node:stream/promises" {
  import { promises } from "node:stream";

  export const pipeline: typeof promises.pipeline;
  export const finished: typeof promises.finished;
  const all: typeof promises;
  export default all;
}

declare namespace NodeJS {
  type Emitter = import("node:events").EventEmitter;

  interface ReadableStream extends Emitter {
    readable: boolean;
    read: (size?: number) => unknown;
    setEncoding: (encoding: string) => this;
    pause: () => this;
    resume: () => this;
    isPaused: () => boolean;
    pipe: <T extends WritableStream>(destination: T, options?: { end?: boolean }) => T;
    unpipe: (destination?: WritableStream) => this;
    unshift: (chunk: unknown, encoding?: string) => void;
    wrap: (stream: ReadableStream) => this;
    [Symbol.asyncIterator]: () => AsyncIterableIterator<unknown>;
  }

  interface WritableStream extends Emitter {
    writable: boolean;
    write: (
      chunk: unknown,
      encoding?: string | ((error?: Error | null) => void),
      callback?: (error?: Error | null) => void,
    ) => boolean;
    end: (chunk?: unknown, encoding?: string | (() => void), callback?: () => void) => this;
  }

  interface ReadWriteStream extends ReadableStream, WritableStream {}
}
