/**
 * The code of `node:fs/promises`: rejecting async operations and `FileHandle`.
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
import { opendir as openDirectory } from "kvik:internal/fs/dir";
import type { Buffer, BufferEncoding } from "node:buffer";

export { constants };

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

const direct = {
  access: rejecting(operations.access),
  stat: rejecting(operations.stat),
  lstat: rejecting(operations.lstat),
  truncate: rejecting(operations.truncate),
  mkdir: rejecting(operations.mkdir),
  rmdir: rejecting(operations.rmdir),
  unlink: rejecting(operations.unlink),
  rm: rejecting(operations.rm),
  rename: rejecting(operations.rename),
  copyFile: rejecting(operations.copyFile),
  cp: rejecting(operations.cp),
  realpath: rejecting(operations.realpathNative, "realpath"),
  readlink: rejecting(operations.readlink),
  symlink: rejecting(operations.symlink),
  link: rejecting(operations.link),
  chmod: rejecting(operations.chmod),
  chown: rejecting(operations.chown),
  lchown: rejecting(operations.lchown),
  utimes: rejecting(operations.utimes),
  lutimes: rejecting(operations.lutimes),
  mkdtemp: rejecting(operations.mkdtemp),
  opendir: rejecting(openDirectory, "opendir"),
};

export const {
  access,
  stat,
  lstat,
  truncate,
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
  opendir,
} = direct;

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

function closed(syscall: string): Error {
  return Object.assign(new Error("file closed"), { code: "EBADF", syscall });
}

/** An open file of `open`. `await using` closes it. */
export class FileHandle {
  #fd: number;
  #closing: Promise<void> | undefined;
  #tail: Promise<unknown> = Promise.resolve();

  constructor(fd: number) {
    this.#fd = fd;
  }

  get fd(): number {
    return this.#fd;
  }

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
  path: PathLike | FileHandle,
  options: BufferEncoding | { encoding: BufferEncoding; flag?: OpenMode },
): Promise<string>;
export function readFile(
  path: PathLike | FileHandle,
  options?: { encoding?: null; flag?: OpenMode } | null,
): Promise<Buffer>;
export function readFile(
  path: PathLike | FileHandle,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer>;
export async function readFile(
  path: PathLike | FileHandle,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer> {
  return path instanceof FileHandle ? await path.readFile(options) : await operations.readFile(pathOf(path), options);
}

export async function writeFile(
  path: PathLike | FileHandle,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): Promise<void> {
  await (path instanceof FileHandle
    ? path.writeFile(data, options)
    : operations.writeFile(pathOf(path), data, options));
}

export async function appendFile(
  path: PathLike | FileHandle,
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
  readdir,
  readFile,
  writeFile,
  appendFile,
  open,
  ...direct,
};
