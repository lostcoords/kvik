/**
 * `fs.ReadStream` and `fs.WriteStream` of Node over the natives of `kvik:internal/fs/native`. They are functions, as
 * in Node, so a package such as graceful-fs can call them on its own object and replace `open`.
 */

import type { Mode, OpenMode, PathLike } from "kvik:internal/fs/core";
import { fdOf, flagsOf, modeOf, optionsOf, pathOf } from "kvik:internal/fs/core";
import * as native from "kvik:internal/fs/native";
import { nextTick } from "kvik:internal/native";
import { coded, invalidArgType } from "kvik:internal/node/errors";
import { validateInteger } from "kvik:internal/node/validators";
import { Buffer, type BufferEncoding } from "node:buffer";
import { finished, Readable, Writable } from "node:stream";

type Callback = (error?: Error | null) => void;

export interface StreamOptions {
  flags?: OpenMode;
  encoding?: BufferEncoding;
  fd?: number | null;
  mode?: Mode;
  autoClose?: boolean;
  emitClose?: boolean;
  start?: number;
  highWaterMark?: number;
  signal?: AbortSignal;
}

export interface ReadStreamOptions extends StreamOptions {
  end?: number;
}

export interface WriteStreamOptions extends StreamOptions {
  flush?: boolean;
}

/** The event that a stream emits when its read or write ends after a `destroy`. */
const ioDone = Symbol("ioDone");
const performingIO = Symbol("performingIO");

/** The file fields of both streams, as Node names them. */
interface FileFields {
  fd: number | null;
  path?: string;
  flags?: OpenMode;
  mode?: Mode;
  start?: number;
  pos?: number;
  flush?: boolean;
  open?: () => void;
  [performingIO]?: boolean;
}

export type ReadStream = Readable & FileFields & { end: number; bytesRead: number };
export type WriteStream = Writable & FileFields & { bytesWritten: number };
type FileStream = ReadStream | WriteStream;

/** Open the file of `this`, or call its own `open`, before the first read or write. */
function construct(this: FileStream, callback: Callback): void {
  if (typeof this.fd === "number") {
    callback();
    return;
  }
  if (typeof this.open === "function") {
    const emit = this.emit;
    this.emit = function emitOpen(this: FileStream, event: string | symbol, ...args: unknown[]): boolean {
      if (event === "open") {
        this.emit = emit;
        callback();
        return emit.call(this, event, ...args);
      }
      if (event === "error") {
        this.emit = emit;
        callback(args[0] as Error);
        return true;
      }
      return emit.call(this, event, ...args);
    };
    this.open();
    return;
  }
  native.openAsync(this.path as string, flagsOf(this.flags, "r"), modeOf(this.mode, 0o666)).then(
    (fd) => {
      this.fd = fd;
      callback();
      this.emit("open", fd);
      this.emit("ready");
    },
    (error: Error) => callback(error),
  );
}

/** Close the file of `this` once its read or write has ended. */
function destroy(this: FileStream, error: Error | null, callback: Callback): void {
  if (this[performingIO]) this.once(ioDone, (failure: Error | null) => close(this, error ?? failure, callback));
  else close(this, error, callback);
}

/** Sync the file of `stream` when it flushes, close it, and pass the error of the close before `error`. */
function close(stream: FileStream, error: Error | null, callback: Callback): void {
  const fd = stream.fd;
  if (fd === null) {
    callback(error);
    return;
  }
  stream.fd = null;
  const closing = async (): Promise<void> => {
    try {
      if (stream.flush) await native.fsyncAsync(fd);
    } finally {
      await native.closeAsync(fd);
    }
  };
  closing().then(
    () => callback(error),
    (failure: Error) => callback(failure),
  );
}

/** Set the file fields of `stream` from `path` and `options`, as both constructors do. */
function setUp(stream: FileFields, path: PathLike, options: StreamOptions, flags: OpenMode): void {
  if (options.fd == null) {
    stream.fd = null;
    stream.path = pathOf(path);
    stream.flags = options.flags ?? flags;
    stream.mode = options.mode ?? 0o666;
  } else {
    stream.fd = fdOf(options.fd);
  }
  if (options.start !== undefined) validateInteger(options.start, "start", 0);
  stream.start = options.start;
  stream.pos = options.start;
}

/** The `pending` and `autoClose` accessors of a stream whose state is `state`. */
function accessors(state: "_readableState" | "_writableState"): PropertyDescriptorMap {
  return {
    pending: {
      get(this: FileStream): boolean {
        return this.fd === null;
      },
      configurable: true,
    },
    autoClose: {
      get(this: Record<typeof state, { autoDestroy: boolean }>): boolean {
        return this[state].autoDestroy;
      },
      set(this: Record<typeof state, { autoDestroy: boolean }>, value: boolean) {
        this[state].autoDestroy = value;
      },
      configurable: true,
    },
  };
}

/** The `fs.ReadStream` of Node: reads the file from `start` to `end`, both included. */
export function ReadStream(this: ReadStream, path: PathLike, options?: ReadStreamOptions | BufferEncoding) {
  if (!(this instanceof ReadStream)) return createReadStream(path, options);
  const settings = { ...optionsOf<ReadStreamOptions>(options) };
  setUp(this, path, settings, "r");
  this.end = settings.end ?? Number.POSITIVE_INFINITY;
  if (this.end !== Number.POSITIVE_INFINITY) {
    validateInteger(this.end, "end", 0);
    if (this.pos !== undefined && this.pos > this.end) {
      throw coded(
        RangeError,
        "ERR_OUT_OF_RANGE",
        `The value of "start" is out of range. It must be <= "end" (here: ${this.end}). Received ${this.pos}`,
      );
    }
  }
  this.bytesRead = 0;
  Readable.call(this, {
    ...settings,
    highWaterMark: settings.highWaterMark ?? 64 * 1024,
    autoDestroy: settings.autoClose ?? true,
  });
  return undefined;
}
Object.setPrototypeOf(ReadStream.prototype, Readable.prototype);
Object.setPrototypeOf(ReadStream, Readable);
Object.defineProperties(ReadStream.prototype, accessors("_readableState"));

Object.assign(ReadStream.prototype, {
  _construct: construct,
  _destroy: destroy,
  /** Read up to `size` bytes, and stop after `end`. */
  _read(this: ReadStream, size: number): void {
    const length = Math.min(this.end - (this.pos ?? this.bytesRead) + 1, size);
    if (length <= 0) {
      this.push(null);
      return;
    }
    this[performingIO] = true;
    native.readFdAsync(this.fd as number, length, this.pos ?? null).then(
      (bytes) => {
        this[performingIO] = false;
        if (this.destroyed) {
          this.emit(ioDone, null);
          return;
        }
        if (bytes.byteLength === 0) {
          this.push(null);
          return;
        }
        if (this.pos !== undefined) this.pos += bytes.byteLength;
        this.bytesRead += bytes.byteLength;
        this.push(Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength));
      },
      (error: Error) => {
        this[performingIO] = false;
        if (this.destroyed) this.emit(ioDone, error);
        else if (this._readableState.autoDestroy) this.destroy(error);
        else {
          this._readableState.errored = error;
          this.emit("error", error);
        }
      },
    );
  },
  /** Destroy the stream, and call `callback` once it has closed. */
  close(this: ReadStream, callback?: Callback): void {
    if (typeof callback === "function") finished(this, callback);
    this.destroy();
  },
});

/** The `fs.WriteStream` of Node: writes from `start`, or at the position of the file. */
export function WriteStream(this: WriteStream, path: PathLike, options?: WriteStreamOptions | BufferEncoding) {
  if (!(this instanceof WriteStream)) return createWriteStream(path, options);
  const settings = optionsOf<WriteStreamOptions>(options);
  setUp(this, path, settings, "w");
  if (settings.flush != null && typeof settings.flush !== "boolean") {
    throw invalidArgType("options.flush", "of type boolean", settings.flush);
  }
  this.flush = settings.flush ?? false;
  this.bytesWritten = 0;
  Writable.call(this, { ...settings, flush: undefined, decodeStrings: true, autoDestroy: settings.autoClose ?? true });
  if (settings.encoding) this.setDefaultEncoding(settings.encoding);
  return undefined;
}
Object.setPrototypeOf(WriteStream.prototype, Writable.prototype);
Object.setPrototypeOf(WriteStream, Writable);
Object.defineProperties(WriteStream.prototype, accessors("_writableState"));

/** Write all of `bytes` at `position`, or at the position of the file. */
async function writeAll(stream: WriteStream, bytes: Uint8Array, position: number | undefined): Promise<void> {
  for (let written = 0; written < bytes.byteLength; ) {
    if (stream.destroyed) throw coded(Error, "ERR_STREAM_DESTROYED", "Cannot call write after a stream was destroyed");
    const count = await native.writeFdAsync(
      stream.fd as number,
      bytes.subarray(written),
      position === undefined ? null : position + written,
    );
    stream.bytesWritten += count;
    written += count;
  }
}

/** Write `bytes` at the position of `stream`, then call `callback`. */
function write(stream: WriteStream, bytes: Uint8Array, callback: Callback): void {
  stream[performingIO] = true;
  const position = stream.pos;
  if (stream.pos !== undefined) stream.pos += bytes.byteLength;
  writeAll(stream, bytes, position).then(
    () => {
      stream[performingIO] = false;
      callback();
      if (stream.destroyed) stream.emit(ioDone, null);
    },
    (error: Error) => {
      stream[performingIO] = false;
      callback(error);
      if (stream.destroyed) stream.emit(ioDone, error);
    },
  );
}

Object.assign(WriteStream.prototype, {
  _construct: construct,
  _destroy: destroy,
  /** Write `chunk`, a `Buffer`. */
  _write(this: WriteStream, chunk: Buffer, _encoding: string, callback: Callback): void {
    write(this, chunk, callback);
  },
  /** Write the buffered chunks as one. */
  _writev(this: WriteStream, chunks: { chunk: Buffer }[], callback: Callback): void {
    write(this, Buffer.concat(chunks.map((pending) => pending.chunk)), callback);
  },
  /** End the stream, and call `callback` once it has closed. */
  close(this: WriteStream, callback?: Callback): void {
    if (callback) {
      if (this.closed) {
        nextTick(callback);
        return;
      }
      this.on("close", callback);
    }
    if (!this._writableState.autoDestroy) this.on("finish", this.destroy);
    this.end();
  },
  destroySoon: Writable.prototype.end,
});

/** A new `fs.ReadStream` of `path`. */
export function createReadStream(path: PathLike, options?: ReadStreamOptions | BufferEncoding): ReadStream {
  return new (ReadStream as unknown as new (...args: Parameters<typeof ReadStream>) => ReadStream)(path, options);
}

/** A new `fs.WriteStream` of `path`. */
export function createWriteStream(path: PathLike, options?: WriteStreamOptions | BufferEncoding): WriteStream {
  return new (WriteStream as unknown as new (...args: Parameters<typeof WriteStream>) => WriteStream)(path, options);
}
