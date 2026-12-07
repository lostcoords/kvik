/**
 * The code of `node:fs/promises`: the operations of `kvik:internal/fs/async`, each with a rejection for a bad
 * argument, and `FileHandle`. Its declaration is `types/fs.d.ts`.
 */

import type { ReadFileOptions, ReadResult, StatOptions, WriteFileOptions, WriteResult } from "kvik:internal/fs/async";
import * as operations from "kvik:internal/fs/async";
import type {
  Dirent,
  Mode,
  OpenMode,
  PathLike,
  ReaddirEntry,
  ReaddirOptions,
  Stats,
  WriteData,
} from "kvik:internal/fs/core";
import { constants, pathOf } from "kvik:internal/fs/core";
import type { Buffer, BufferEncoding } from "node:buffer";
import type { FileHandle as Handle } from "node:fs/promises";

export { constants };

/**
 * `operation` with a rejection for a bad argument, as `node:fs/promises` gives each function.
 *
 * @param operation An operation of `kvik:internal/fs/async`.
 * @param name The name of the function. The default is the name of `operation`.
 * @returns The function.
 */
function rejecting<A extends unknown[], T>(
  operation: (...args: A) => Promise<T>,
  name = operation.name,
): (...args: A) => Promise<T> {
  const rejected = (...args: A): Promise<T> => {
    try {
      return operation(...args);
    } catch (error) {
      return Promise.reject(error);
    }
  };
  return Object.defineProperty(rejected, "name", { value: name });
}

export const access = rejecting(operations.access);
export const stat = rejecting(operations.stat);
export const lstat = rejecting(operations.lstat);
export const truncate = rejecting(operations.truncate);
export const mkdir = rejecting(operations.mkdir);
export const rmdir = rejecting(operations.rmdir);
export const unlink = rejecting(operations.unlink);
export const rm = rejecting(operations.rm);
export const rename = rejecting(operations.rename);
export const copyFile = rejecting(operations.copyFile);
export const cp = rejecting(operations.cp);
export const realpath = rejecting(operations.realpathNative, "realpath");
export const readlink = rejecting(operations.readlink);
export const symlink = rejecting(operations.symlink);
export const link = rejecting(operations.link);
export const chmod = rejecting(operations.chmod);
export const chown = rejecting(operations.chown);
export const lchown = rejecting(operations.lchown);
export const utimes = rejecting(operations.utimes);
export const lutimes = rejecting(operations.lutimes);
export const mkdtemp = rejecting(operations.mkdtemp);

export function readdir(path: PathLike, options: ReaddirOptions & { withFileTypes: true }): Promise<Dirent[]>;
export function readdir(
  path: PathLike,
  options?: { encoding?: BufferEncoding | null; withFileTypes?: false; recursive?: boolean } | BufferEncoding | null,
): Promise<string[]>;
export function readdir(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): Promise<ReaddirEntry[]>;
export async function readdir(
  path: PathLike,
  options?: ReaddirOptions | BufferEncoding | null,
): Promise<ReaddirEntry[]> {
  return await operations.readdir(path, options);
}

/** The error of an operation on a `FileHandle` that is closed: `EBADF`, as Node gives it. */
function closed(syscall: string): Error {
  return Object.assign(new Error("file closed"), { code: "EBADF", syscall });
}

/** An open file of `open`. `await using` closes it. */
class FileHandle {
  #fd: number;
  #closing: Promise<void> | undefined;
  #tail: Promise<unknown> = Promise.resolve();

  /** The handle of the open descriptor `fd`. */
  constructor(fd: number) {
    this.#fd = fd;
  }

  /** The file descriptor, or -1 after `close`. */
  get fd(): number {
    return this.#fd;
  }

  /**
   * Run `operation` on the descriptor after the operations that came before it, so a write keeps its place and `close`
   * waits for each of them.
   */
  #run<T>(syscall: string, operation: (fd: number) => Promise<T>): Promise<T> {
    if (this.#fd === -1) return Promise.reject(closed(syscall));
    const fd = this.#fd;
    const done = this.#tail.then(() => operation(fd));
    this.#tail = done.catch(() => undefined);
    return done;
  }

  read<T extends ArrayBufferView>(
    buffer: T,
    offset?: number | null,
    length?: number | null,
    position?: number | bigint | null,
  ): Promise<ReadResult<T>>;
  read<T extends ArrayBufferView>(
    buffer: T,
    options?: { offset?: number; length?: number; position?: number | bigint | null },
  ): Promise<ReadResult<T>>;
  read(options?: {
    buffer?: ArrayBufferView;
    offset?: number;
    length?: number;
    position?: number | bigint | null;
  }): Promise<ReadResult<ArrayBufferView>>;
  read(...args: unknown[]): Promise<ReadResult<ArrayBufferView>> {
    return this.#run("read", (fd) => operations.read(fd, ...args));
  }

  write<T extends ArrayBufferView>(
    data: T,
    offset?: number | null,
    length?: number | null,
    position?: number | null,
  ): Promise<WriteResult<T>>;
  write<T extends ArrayBufferView>(
    data: T,
    options?: { offset?: number; length?: number; position?: number | null },
  ): Promise<WriteResult<T>>;
  write<T extends string>(data: T, position?: number | null, encoding?: BufferEncoding): Promise<WriteResult<T>>;
  write(data: unknown, ...args: unknown[]): Promise<WriteResult<WriteData>> {
    return this.#run("write", (fd) => operations.write(fd, data, ...args));
  }

  readFile(options?: ReadFileOptions | BufferEncoding | null): Promise<string | Buffer> {
    return this.#run("readFile", (fd) => operations.readFile(fd, options));
  }

  writeFile(data: WriteData, options?: WriteFileOptions | BufferEncoding | null): Promise<void> {
    return this.#run("writeFile", (fd) => operations.writeFile(fd, data, options));
  }

  appendFile(data: WriteData, options?: WriteFileOptions | BufferEncoding | null): Promise<void> {
    return this.#run("writeFile", (fd) => operations.appendFile(fd, data, options));
  }

  stat(options?: StatOptions): Promise<Stats> {
    return this.#run("fstat", (fd) => operations.fstat(fd, options));
  }

  truncate(length?: number): Promise<void> {
    return this.#run("ftruncate", (fd) => operations.ftruncate(fd, length));
  }

  chmod(mode: Mode): Promise<void> {
    return this.#run("fchmod", (fd) => operations.fchmod(fd, mode));
  }

  utimes(atime: number | string | Date, mtime: number | string | Date): Promise<void> {
    return this.#run("futime", (fd) => operations.futimes(fd, atime, mtime));
  }

  sync(): Promise<void> {
    return this.#run("fsync", operations.fsync);
  }

  /** Close the descriptor after the operations that are running. A second call does nothing. */
  close(): Promise<void> {
    this.#closing ??= (async () => {
      const fd = this.#fd;
      this.#fd = -1;
      await this.#tail;
      if (fd !== -1) await operations.close(fd);
    })();
    return this.#closing;
  }

  async [Symbol.asyncDispose](): Promise<void> {
    await this.close();
  }
}

export function readFile(
  path: PathLike | Handle,
  options: BufferEncoding | { encoding: BufferEncoding; flag?: OpenMode },
): Promise<string>;
export function readFile(
  path: PathLike | Handle,
  options?: { encoding?: null; flag?: OpenMode } | null,
): Promise<Buffer>;
export function readFile(
  path: PathLike | Handle,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer>;
export async function readFile(
  path: PathLike | Handle,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer> {
  return path instanceof FileHandle ? await path.readFile(options) : await operations.readFile(pathOf(path), options);
}

export async function writeFile(
  path: PathLike | Handle,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): Promise<void> {
  await (path instanceof FileHandle
    ? path.writeFile(data, options)
    : operations.writeFile(pathOf(path), data, options));
}

export async function appendFile(
  path: PathLike | Handle,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): Promise<void> {
  await (path instanceof FileHandle
    ? path.appendFile(data, options)
    : operations.appendFile(pathOf(path), data, options));
}

export async function open(path: PathLike, flags?: OpenMode, mode?: Mode): Promise<FileHandle> {
  return new FileHandle(await operations.open(path, flags, mode));
}

export default {
  constants,
  access,
  stat,
  lstat,
  readFile,
  writeFile,
  appendFile,
  truncate,
  readdir,
  mkdir,
  rmdir,
  unlink,
  rm,
  rename,
  copyFile,
  cp,
  realpath,
  readlink,
  symlink,
  link,
  chmod,
  chown,
  lchown,
  utimes,
  lutimes,
  mkdtemp,
  open,
};
