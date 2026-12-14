/**
 * `fs.Dir`, `opendir`, and `opendirSync` of Node, after `lib/internal/fs/dir.js`: a directory read `bufferSize`
 * entries at a time, in the order of the system.
 */

import type { PathLike } from "kvik:internal/fs/core";
import { Dirent, encoded, optionsOf, pathOf } from "kvik:internal/fs/core";
import type { DirHandle } from "kvik:internal/fs/native";
import * as native from "kvik:internal/fs/native";
import { nextTick } from "kvik:internal/native";
import { currentFrame, runInFrame } from "kvik:internal/node/context";
import { coded } from "kvik:internal/node/errors";
import { validateFunction, validateInteger } from "kvik:internal/node/validators";
import type { Buffer, BufferEncoding } from "node:buffer";
import { join } from "node:path";

export interface OpenDirOptions {
  encoding?: BufferEncoding | "buffer" | null;
  bufferSize?: number;
  recursive?: boolean;
}

type Settings = OpenDirOptions & { bufferSize: number };

type Entry = Dirent<string | Buffer>;

type Callback<T> = (error: Error | null, value?: T) => void;

/** A directory below the opened one, in the recursive mode. */
interface Folder {
  handle: DirHandle;
  path: string;
}

/** @returns The `ERR_DIR_CLOSED` error of Node. */
function dirClosed(): Error {
  return coded(Error, "ERR_DIR_CLOSED", "Directory handle was closed");
}

/**
 * A callback that calls `callback` on the next tick, in the async context of the caller.
 *
 * @param callback The callback of the user.
 * @returns The callback for the outcome of the operation.
 */
function later<T>(callback: Callback<T>): Callback<T> {
  const frame = currentFrame();
  return (error, value) => nextTick(() => runInFrame(frame, callback, undefined, error ? [error] : [null, value]));
}

/**
 * A callback that settles a new promise.
 *
 * @param run The operation, given the callback.
 * @returns The promise of the outcome.
 */
function promised<T>(run: (done: Callback<T>) => void): Promise<T> {
  return new Promise((resolve, reject) => run((error, value) => (error ? reject(error) : resolve(value as T))));
}

/** An open directory, as `fs.Dir` of Node. */
export class Dir {
  readonly #handle: DirHandle;
  readonly #path: string;
  readonly #encoding: OpenDirOptions["encoding"];
  readonly #bufferSize: number;
  readonly #recursive: boolean;
  readonly #entries: { entry: Entry; name: string }[] = [];
  #below: Folder[] = [];
  #closed = false;
  #queue: (() => void)[] | null = null;

  /**
   * A directory read with the checked `settings`.
   *
   * @param handle The open directory.
   * @param path The path given to `opendir`.
   * @param settings The checked options.
   */
  constructor(handle: DirHandle, path: string, settings: Settings) {
    this.#handle = handle;
    this.#path = path;
    this.#encoding = settings.encoding;
    this.#bufferSize = settings.bufferSize;
    this.#recursive = settings.recursive === true;
  }

  /** @returns The path given to `opendir`. */
  get path(): string {
    return this.#path;
  }

  /**
   * Add the entries of `names`, pairs of name and `UV_DIRENT_*` number, read in the directory `path`.
   *
   * @param path The directory of the entries.
   * @param names The flat pairs from the native read.
   */
  #add(path: string, names: string[]): void {
    for (let index = 0; index < names.length; index += 2) {
      const name = names[index] ?? "";
      const entry = new Dirent(encoded(name, this.#encoding), Number(names[index + 1]), path);
      this.#entries.push({ entry, name });
    }
  }

  /** @returns The next read entry, after the directories below have their turn as in Node, or `undefined`. */
  #next(): Entry | undefined {
    while (this.#entries.length === 0 && this.#below.length > 0) {
      const folder = this.#below.shift() as Folder;
      const names = native.dirRead(folder.handle, this.#bufferSize);
      if (names === undefined) {
        native.dirClose(folder.handle);
      } else {
        this.#add(folder.path, names);
        this.#below.push(folder);
      }
    }

    const next = this.#entries.shift();
    if (next === undefined) return undefined;
    if (this.#recursive && next.entry.isDirectory()) {
      const path = join(next.entry.parentPath, next.name);
      this.#below.push({ handle: native.opendir(path), path });
    }
    return next.entry;
  }

  /**
   * @param names The pairs of a native read of the directory itself, or `undefined` at the end.
   * @returns The next entry, or `null` at the end.
   */
  #after(names: string[] | undefined): Entry | null {
    if (names === undefined) return null;
    this.#add(this.#path, names);
    return this.#next() ?? null;
  }

  /**
   * Read the next entry after the operations queued before.
   *
   * @param done Called with the entry, or `null` at the end.
   */
  #read(done: Callback<Entry | null>): void {
    if (this.#closed) {
      done(dirClosed());
    } else if (this.#queue !== null) {
      this.#queue.push(() => this.#read(done));
    } else {
      let entry: Entry | undefined;
      try {
        entry = this.#next();
      } catch (error) {
        done(error as Error);
        return;
      }
      if (entry !== undefined) done(null, entry);
      else this.#readNative(done);
    }
  }

  /**
   * Read the directory itself off the main thread, then run the operations queued meanwhile.
   *
   * @param done Called with the entry, or `null` at the end.
   */
  #readNative(done: Callback<Entry | null>): void {
    this.#queue = [];
    const finish = (error: Error | null, entry?: Entry | null): void => {
      done(error, entry);
      const queue = this.#queue ?? [];
      this.#queue = null;
      for (const operation of queue) operation();
    };
    native
      .dirReadAsync(this.#handle, this.#bufferSize)
      .then((names) => this.#after(names))
      .then(
        (entry) => finish(null, entry),
        (error: Error) => finish(error),
      );
  }

  /**
   * Close the directory after the operations queued before.
   *
   * @param done Called when closed.
   */
  #closeQueued(done: Callback<void>): void {
    if (this.#closed) {
      done(dirClosed());
    } else if (this.#queue !== null) {
      this.#queue.push(() => this.#closeQueued(done));
    } else {
      this.#close();
      done(null);
    }
  }

  /** Close the directory and the directories below. */
  #close(): void {
    for (const folder of this.#below) native.dirClose(folder.handle);
    this.#below = [];
    this.#closed = true;
    native.dirClose(this.#handle);
  }

  /** Throw when the directory is closed, or waits for a native read. */
  #checkSync(): void {
    if (this.#closed) throw dirClosed();
    if (this.#queue !== null) {
      throw coded(
        Error,
        "ERR_DIR_CONCURRENT_OPERATION",
        "Cannot do synchronous work on directory handle with concurrent asynchronous operations",
      );
    }
  }

  read(): Promise<Entry | null>;
  read(callback: Callback<Entry | null>): void;
  /**
   * Read the next entry, or `null` at the end.
   *
   * @param callback Called with the entry, instead of the promise.
   * @returns The entry without a callback.
   */
  read(callback?: Callback<Entry | null>): Promise<Entry | null> | undefined {
    if (callback === undefined) return promised((done) => this.#read(done));
    if (this.#closed) throw dirClosed();
    validateFunction(callback, "callback");
    this.#read(later(callback));
    return undefined;
  }

  /** @returns The next entry, or `null` at the end. */
  readSync(): Entry | null {
    this.#checkSync();
    return this.#next() ?? this.#after(native.dirRead(this.#handle, this.#bufferSize));
  }

  close(): Promise<void>;
  close(callback: Callback<void>): void;
  /**
   * Close the directory after the operations before.
   *
   * @param callback Called when closed, instead of the promise.
   * @returns The close without a callback.
   */
  close(callback?: Callback<void>): Promise<void> | undefined {
    if (callback === undefined) return promised((done) => this.#closeQueued(done));
    validateFunction(callback, "callback");
    this.#closeQueued(later(callback));
    return undefined;
  }

  /** Close the directory now. */
  closeSync(): void {
    this.#checkSync();
    this.#close();
  }

  /** @returns Each entry, then a close. */
  async *entries(): AsyncGenerator<Entry> {
    try {
      for (;;) {
        const entry = await this.read();
        if (entry === null) break;
        yield entry;
      }
    } finally {
      await this.close();
    }
  }

  declare [Symbol.asyncIterator]: () => AsyncGenerator<Entry>;

  /** Close the directory, unless it is closed. */
  [Symbol.dispose](): void {
    if (!this.#closed) this.closeSync();
  }

  /** @returns The close, unless the directory is closed. */
  async [Symbol.asyncDispose](): Promise<void> {
    if (!this.#closed) await this.close();
  }
}

Object.defineProperty(Dir.prototype, Symbol.asyncIterator, {
  value: Dir.prototype.entries,
  writable: true,
  configurable: true,
});

/**
 * @param options The options, or an encoding.
 * @returns The options with a checked `bufferSize`.
 */
function settingsOf(options: unknown): Settings {
  const settings = { bufferSize: 32, ...optionsOf<OpenDirOptions>(options) };
  validateInteger(settings.bufferSize, "options.bufferSize", 1, 4_294_967_295);
  return settings;
}

/**
 * Open a directory, then check the options, as Node does.
 *
 * @param path The directory.
 * @param options The options, or an encoding.
 * @returns The open directory.
 */
export function opendirSync(path: PathLike, options?: OpenDirOptions | BufferEncoding | null): Dir {
  const target = pathOf(path);
  const handle = native.opendir(target);
  try {
    return new Dir(handle, target, settingsOf(options));
  } catch (error) {
    native.dirClose(handle);
    throw error;
  }
}

/**
 * Check the options, then open a directory, as Node does.
 *
 * @param path The directory.
 * @param options The options, or an encoding.
 * @returns The open directory.
 */
export function opendir(path: PathLike, options?: OpenDirOptions | BufferEncoding | null): Promise<Dir> {
  const target = pathOf(path);
  const settings = settingsOf(options);
  return native.opendirAsync(target).then((handle) => new Dir(handle, target, settings));
}
