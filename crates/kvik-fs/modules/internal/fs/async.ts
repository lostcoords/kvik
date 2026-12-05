/**
 * The async operations of `node:fs`. Each one checks its arguments with a throw and gives the promise of its work, so
 * the callback form of `node:fs` throws a bad argument, and `node:fs/promises` rejects with it.
 */

import { systemAsync, systemError } from "kvik:internal/errors";
import type {
  CopyOptions,
  Mode,
  OpenMode,
  PathLike,
  ReaddirEntry,
  ReaddirOptions,
  RmOptions,
  WriteData,
} from "kvik:internal/fs/core";
import {
  accessMode,
  bytesOf,
  copyError,
  decoded,
  directoryError,
  fdOf,
  flagsOf,
  isFd,
  modeOf,
  optionsOf,
  pathOf,
  positionOf,
  readdirAsync,
  Stats,
  secondsOf,
} from "kvik:internal/fs/core";
import * as native from "kvik:internal/fs/native";
import type { BufferEncoding } from "node:buffer";

/** The options of `readFile`. */
export interface ReadFileOptions {
  encoding?: BufferEncoding | null;
  flag?: OpenMode;
}

/** The options of `writeFile` and `appendFile`. */
export interface WriteFileOptions {
  encoding?: BufferEncoding | null;
  mode?: Mode;
  flag?: OpenMode;
}

/** The options of `mkdir`. */
export interface MkdirOptions {
  recursive?: boolean;
  mode?: Mode;
}

/** The options of `stat` and `lstat`. */
export interface StatOptions {
  bigint?: boolean;
}

export function access(path: PathLike, mode?: number): Promise<void> {
  return systemAsync(native.accessAsync(pathOf(path), accessMode(mode))).then(() => undefined);
}

export function stat(path: PathLike, _options?: StatOptions): Promise<Stats> {
  return systemAsync(native.statAsync(pathOf(path), true)).then((facts) => new Stats(facts));
}

export function lstat(path: PathLike, _options?: StatOptions): Promise<Stats> {
  return systemAsync(native.statAsync(pathOf(path), false)).then((facts) => new Stats(facts));
}

export function fstat(fd: number, _options?: StatOptions): Promise<Stats> {
  return systemAsync(native.fstatAsync(fdOf(fd))).then((facts) => new Stats(facts));
}

export function readFile(
  path: PathLike | number,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Uint8Array> {
  const settings = optionsOf<ReadFileOptions>(options);
  const bytes = isFd(path)
    ? native.readFdAsync(fdOf(path), undefined, null)
    : native.readFileAsync(pathOf(path), flagsOf(settings.flag, "r"));
  return systemAsync(bytes).then((read) => decoded(read, settings.encoding));
}

/** Write `data` to `path` with the flags `fallback` when the options give none. */
function write(
  path: PathLike | number,
  data: WriteData,
  options: WriteFileOptions | BufferEncoding | null | undefined,
  fallback: string,
): Promise<void> {
  const settings = optionsOf<WriteFileOptions>(options);
  const bytes = bytesOf(data, settings.encoding);
  if (isFd(path)) return writeAll(fdOf(path), bytes);
  const done = native.writeFileAsync(
    pathOf(path),
    bytes,
    flagsOf(settings.flag, fallback),
    modeOf(settings.mode, 0o666),
  );
  return systemAsync(done).then(() => undefined);
}

/** Write each byte of `bytes` to `fd`. */
async function writeAll(fd: number, bytes: Uint8Array): Promise<void> {
  let written = 0;
  while (written < bytes.byteLength) {
    written += await systemAsync(native.writeFdAsync(fd, bytes.subarray(written), null));
  }
}

export function writeFile(
  path: PathLike | number,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): Promise<void> {
  return write(path, data, options, "w");
}

export function appendFile(
  path: PathLike | number,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): Promise<void> {
  return write(path, data, options, "a");
}

export function open(path: PathLike, flags?: OpenMode, mode?: Mode): Promise<number> {
  return systemAsync(native.openAsync(pathOf(path), flagsOf(flags, "r"), modeOf(mode, 0o666)));
}

export function close(fd: number): Promise<void> {
  return systemAsync(native.closeAsync(fdOf(fd))).then(() => undefined);
}

/** The bytes that a `read` gives: the count, and the buffer. */
export interface ReadResult<T extends ArrayBufferView> {
  bytesRead: number;
  buffer: T;
}

/** The bytes that a `write` wrote: the count, and the data. */
export interface WriteResult<T> {
  bytesWritten: number;
  buffer: T;
}

/** Read at most `length` bytes of `fd` at `position` into `buffer` from `offset`. */
export function read<T extends ArrayBufferView>(
  fd: number,
  buffer: T,
  offset = 0,
  length?: number,
  position?: number | bigint | null,
): Promise<ReadResult<T>> {
  const target = bytesOf(buffer);
  const count = length ?? target.byteLength - offset;
  return systemAsync(native.readFdAsync(fdOf(fd), count, positionOf(position))).then((bytes) => {
    target.set(bytes, offset);
    return { bytesRead: bytes.byteLength, buffer };
  });
}

/** Write `data` to `fd` with one call, at `position`, or at the position of `fd`. */
export function writeData<T extends WriteData>(
  fd: number,
  data: T,
  offset?: number,
  length?: number,
  position?: number | null,
): Promise<WriteResult<T>> {
  let bytes = bytesOf(data);
  if (typeof data !== "string")
    bytes = bytes.subarray(offset ?? 0, length === undefined ? undefined : (offset ?? 0) + length);
  const at = typeof data === "string" ? positionOf(offset) : positionOf(position);
  return systemAsync(native.writeFdAsync(fdOf(fd), bytes, at)).then((bytesWritten) => ({ bytesWritten, buffer: data }));
}

export function fsync(fd: number): Promise<void> {
  return systemAsync(native.fsyncAsync(fdOf(fd))).then(() => undefined);
}

export function ftruncate(fd: number, length = 0): Promise<void> {
  return systemAsync(native.ftruncateAsync(fdOf(fd), length)).then(() => undefined);
}

export function fchmod(fd: number, mode: Mode): Promise<void> {
  return systemAsync(native.fchmodAsync(fdOf(fd), modeOf(mode, 0))).then(() => undefined);
}

export function futimes(fd: number, atime: number | string | Date, mtime: number | string | Date): Promise<void> {
  const done = native.futimesAsync(fdOf(fd), secondsOf(atime, "atime"), secondsOf(mtime, "mtime"));
  return systemAsync(done).then(() => undefined);
}

export function truncate(path: PathLike, length = 0): Promise<void> {
  return systemAsync(native.truncateAsync(pathOf(path), length)).then(() => undefined);
}

export function readdir(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): Promise<ReaddirEntry[]> {
  return readdirAsync(pathOf(path), optionsOf<ReaddirOptions>(options));
}

export function mkdir(path: PathLike, options?: MkdirOptions | Mode): Promise<string | undefined> {
  const settings = typeof options === "object" && options !== null ? options : { mode: options };
  const done = native.mkdirAsync(pathOf(path), settings.recursive === true, modeOf(settings.mode, 0o777));
  return systemAsync(done);
}

export function rmdir(path: PathLike, _options?: object): Promise<void> {
  return systemAsync(native.rmdirAsync(pathOf(path))).then(() => undefined);
}

export function unlink(path: PathLike): Promise<void> {
  return systemAsync(native.unlinkAsync(pathOf(path))).then(() => undefined);
}

export function rm(path: PathLike, options?: RmOptions): Promise<void> {
  const target = pathOf(path);
  const settings = options ?? {};
  return (async () => {
    let facts: native.Facts;
    try {
      facts = await native.statAsync(target, false);
    } catch (failure) {
      const error = systemError(failure) as { code?: string };
      if (settings.force === true && error.code === "ENOENT") return;
      throw error;
    }
    if (new Stats(facts).isDirectory() && settings.recursive !== true) throw directoryError(target);
    await systemAsync(native.rmTreeAsync(target));
  })();
}

export function rename(oldPath: PathLike, newPath: PathLike): Promise<void> {
  return systemAsync(native.renameAsync(pathOf(oldPath, "oldPath"), pathOf(newPath, "newPath"))).then(() => undefined);
}

export function copyFile(source: PathLike, destination: PathLike, mode?: number): Promise<void> {
  const exclusive = (modeOf(mode, 0) & 1) !== 0;
  const done = native.copyFileAsync(pathOf(source, "src"), pathOf(destination, "dest"), exclusive);
  return systemAsync(done).then(() => undefined);
}

export function realpath(
  path: PathLike,
  options?: { encoding?: BufferEncoding | "buffer" | null } | BufferEncoding | null,
): Promise<string | Uint8Array> {
  const settings = optionsOf<{ encoding?: BufferEncoding | "buffer" | null }>(options);
  return systemAsync(native.realpathAsync(pathOf(path))).then((real) =>
    settings.encoding === "buffer" ? decoded(new TextEncoder().encode(real), "buffer") : real,
  );
}

export function readlink(path: PathLike, _options?: object | string | null): Promise<string> {
  return systemAsync(native.readlinkAsync(pathOf(path)));
}

export function symlink(target: PathLike, path: PathLike, _type?: string | null): Promise<void> {
  return systemAsync(native.symlinkAsync(pathOf(target, "target"), pathOf(path))).then(() => undefined);
}

export function link(existingPath: PathLike, newPath: PathLike): Promise<void> {
  const done = native.linkAsync(pathOf(existingPath, "existingPath"), pathOf(newPath, "newPath"));
  return systemAsync(done).then(() => undefined);
}

export function chmod(path: PathLike, mode: Mode): Promise<void> {
  return systemAsync(native.chmodAsync(pathOf(path), modeOf(mode, 0))).then(() => undefined);
}

export function chown(path: PathLike, uid: number, gid: number): Promise<void> {
  return systemAsync(native.chownAsync(pathOf(path), uid, gid, true)).then(() => undefined);
}

export function lchown(path: PathLike, uid: number, gid: number): Promise<void> {
  return systemAsync(native.chownAsync(pathOf(path), uid, gid, false)).then(() => undefined);
}

export function utimes(path: PathLike, atime: number | string | Date, mtime: number | string | Date): Promise<void> {
  const done = native.utimesAsync(pathOf(path), secondsOf(atime, "atime"), secondsOf(mtime, "mtime"), true);
  return systemAsync(done).then(() => undefined);
}

export function lutimes(path: PathLike, atime: number | string | Date, mtime: number | string | Date): Promise<void> {
  const done = native.utimesAsync(pathOf(path), secondsOf(atime, "atime"), secondsOf(mtime, "mtime"), false);
  return systemAsync(done).then(() => undefined);
}

export function mkdtemp(prefix: string, _options?: object | string | null): Promise<string> {
  return systemAsync(native.mkdtempAsync(pathOf(prefix, "prefix")));
}

/** Copy `source` to `destination`, as `cp` of Node does. */
async function copy(source: string, destination: string, options: CopyOptions): Promise<void> {
  if (options.filter !== undefined && !(await options.filter(source, destination))) return;
  const from = new Stats(await systemAsync(native.statAsync(source, false)));
  if (from.isDirectory()) {
    if (options.recursive !== true) {
      throw copyError("ERR_FS_EISDIR", `Recursive option is required to copy a directory: ${source}`);
    }
    await systemAsync(native.mkdirAsync(destination, true, from.mode & 0o7777));
    for (const entry of await systemAsync(native.readdirAsync(source))) {
      await copy(`${source}/${entry.name}`, `${destination}/${entry.name}`, options);
    }
    return;
  }
  const exists = await native.statAsync(destination, false).then(
    () => true,
    () => false,
  );
  if (exists && options.force === false) {
    if (options.errorOnExist === true)
      throw copyError("ERR_FS_CP_EEXIST", `Target already exists: cp returned EEXIST (${destination} already exists)`);
    return;
  }
  if (from.isSymbolicLink()) {
    if (exists) await systemAsync(native.unlinkAsync(destination));
    await systemAsync(native.symlinkAsync(await systemAsync(native.readlinkAsync(source)), destination));
    return;
  }
  await systemAsync(native.copyFileAsync(source, destination, false));
  if (options.preserveTimestamps === true) {
    await systemAsync(native.utimesAsync(destination, from.atimeMs / 1000, from.mtimeMs / 1000, true));
  }
}

export function cp(source: PathLike, destination: PathLike, options?: CopyOptions): Promise<void> {
  return copy(pathOf(source, "src"), pathOf(destination, "dest"), options ?? {});
}
