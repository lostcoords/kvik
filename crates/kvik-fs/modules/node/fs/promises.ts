/**
 * The code of `node:fs/promises`: the operations of `kvik:internal/fs/async`, each with a rejection for a bad
 * argument, and `FileHandle`. Its declaration is `types/fs.d.ts`.
 */

import type { ReadFileOptions, ReadResult, StatOptions, WriteFileOptions, WriteResult } from "kvik:internal/fs/async";
import * as operations from "kvik:internal/fs/async";
import type { Dirent, Mode, OpenMode, PathLike, ReaddirOptions, WriteData } from "kvik:internal/fs/core";
import { constants, type Stats } from "kvik:internal/fs/core";
import type { Buffer, BufferEncoding } from "node:buffer";

export { constants };

/**
 * `operation` with a rejection for a bad argument, as `node:fs/promises` gives each function.
 *
 * @param operation An operation of `kvik:internal/fs/async`.
 * @returns The function.
 */
function rejecting<A extends unknown[], T>(operation: (...args: A) => Promise<T>): (...args: A) => Promise<T> {
  return async (...args) => await operation(...args);
}

export const access = rejecting(operations.access);
export const stat = rejecting(operations.stat);
export const lstat = rejecting(operations.lstat);
export function readFile(
  path: PathLike | number,
  options: BufferEncoding | { encoding: BufferEncoding; flag?: OpenMode },
): Promise<string>;
export function readFile(
  path: PathLike | number,
  options?: { encoding?: null; flag?: OpenMode } | null,
): Promise<Buffer>;
export function readFile(
  path: PathLike | number,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer>;
export async function readFile(
  path: PathLike | number,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer> {
  return (await operations.readFile(path, options)) as string | Buffer;
}
export const writeFile = rejecting(operations.writeFile);
export const appendFile = rejecting(operations.appendFile);
export const truncate = rejecting(operations.truncate);
export function readdir(path: PathLike, options: ReaddirOptions & { withFileTypes: true }): Promise<Dirent[]>;
export function readdir(
  path: PathLike,
  options?: { encoding?: BufferEncoding | null; withFileTypes?: false; recursive?: boolean } | BufferEncoding | null,
): Promise<string[]>;
export function readdir(
  path: PathLike,
  options?: ReaddirOptions | BufferEncoding | null,
): Promise<(string | Buffer | Dirent)[]>;
export async function readdir(
  path: PathLike,
  options?: ReaddirOptions | BufferEncoding | null,
): Promise<(string | Buffer | Dirent)[]> {
  return await operations.readdir(path, options);
}
export const mkdir = rejecting(operations.mkdir);
export const rmdir = rejecting(operations.rmdir);
export const unlink = rejecting(operations.unlink);
export const rm = rejecting(operations.rm);
export const rename = rejecting(operations.rename);
export const copyFile = rejecting(operations.copyFile);
export const cp = rejecting(operations.cp);
export const realpath = rejecting(operations.realpath);
export const readlink = rejecting(operations.readlink);
export const symlink = rejecting(operations.symlink);
export const link = rejecting(operations.link);
export const chmod = rejecting(operations.chmod);
export const chown = rejecting(operations.chown);
export const lchown = rejecting(operations.lchown);
export const utimes = rejecting(operations.utimes);
export const lutimes = rejecting(operations.lutimes);
export const mkdtemp = rejecting(operations.mkdtemp);

/** An open file of `open`. `await using` closes it. */
export class FileHandle {
  /** The file descriptor, or -1 after `close`. */
  fd: number;

  /** The handle of the open descriptor `fd`. */
  constructor(fd: number) {
    this.fd = fd;
  }

  async read<T extends ArrayBufferView>(
    buffer: T,
    offset?: number,
    length?: number,
    position?: number | bigint | null,
  ): Promise<ReadResult<T>> {
    return await operations.read(this.fd, buffer, offset, length, position);
  }

  async write<T extends WriteData>(
    data: T,
    offset?: number,
    length?: number,
    position?: number | null,
  ): Promise<WriteResult<T>> {
    return await operations.writeData(this.fd, data, offset, length, position);
  }

  async readFile(options?: ReadFileOptions | BufferEncoding | null): Promise<string | Uint8Array> {
    return await operations.readFile(this.fd, options);
  }

  async writeFile(data: WriteData, options?: WriteFileOptions | BufferEncoding | null): Promise<void> {
    await operations.writeFile(this.fd, data, options);
  }

  async appendFile(data: WriteData, options?: WriteFileOptions | BufferEncoding | null): Promise<void> {
    await operations.appendFile(this.fd, data, options);
  }

  async stat(options?: StatOptions): Promise<Stats> {
    return await operations.fstat(this.fd, options);
  }

  async truncate(length?: number): Promise<void> {
    await operations.ftruncate(this.fd, length);
  }

  async chmod(mode: Mode): Promise<void> {
    await operations.fchmod(this.fd, mode);
  }

  async utimes(atime: number | string | Date, mtime: number | string | Date): Promise<void> {
    await operations.futimes(this.fd, atime, mtime);
  }

  async sync(): Promise<void> {
    await operations.fsync(this.fd);
  }

  /** Close the descriptor. A second call does nothing. */
  async close(): Promise<void> {
    if (this.fd === -1) return;
    const fd = this.fd;
    this.fd = -1;
    await operations.close(fd);
  }

  async [Symbol.asyncDispose](): Promise<void> {
    await this.close();
  }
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
  FileHandle,
};
