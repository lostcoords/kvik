/**
 * The async operations of `node:fs`. Each one checks its arguments with a throw and gives the promise of its work, so
 * the callback form of `node:fs` throws a bad argument, and `node:fs/promises` rejects with it.
 */

import { systemAsync } from "kvik:internal/errors";
import type {
  Mode,
  OpenMode,
  PathLike,
  ReaddirEntry,
  ReaddirOptions,
  RmOptions,
  WriteData,
  WriteFileSettings,
} from "kvik:internal/fs/core";
import {
  bitsOf,
  bytesOf,
  decoded,
  encoded,
  fdOf,
  flagsOf,
  isFd,
  lengthOf,
  mkdirOptionsOf,
  modeOf,
  optionsOf,
  ownerOf,
  pathOf,
  readdirOptionsOf,
  readdirResult,
  readPlanOf,
  rmOptionsOf,
  Stats,
  secondsOf,
  statOptionsOf,
  validateRmdirOptions,
  validateSymlinkType,
  writeFileOptionsOf,
  writePlanOf,
} from "kvik:internal/fs/core";
import * as native from "kvik:internal/fs/native";
import type { Buffer, BufferEncoding } from "node:buffer";

export { cp } from "kvik:internal/fs/cp";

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
  flush?: boolean;
}

/** The options of `stat` and `lstat`. */
export interface StatOptions {
  bigint?: false;
}

/** The options of `realpath`, `readlink`, and `mkdtemp`. */
export interface EncodingOptions {
  encoding?: BufferEncoding | "buffer" | null;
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

export function access(path: PathLike, mode?: number): Promise<void> {
  return systemAsync(native.accessAsync(pathOf(path), bitsOf(mode)));
}

export function stat(path: PathLike, options?: StatOptions): Promise<Stats> {
  statOptionsOf(options);
  return systemAsync(native.statAsync(pathOf(path), true)).then((facts) => new Stats(facts));
}

export function lstat(path: PathLike, options?: StatOptions): Promise<Stats> {
  statOptionsOf(options);
  return systemAsync(native.statAsync(pathOf(path), false)).then((facts) => new Stats(facts));
}

export function fstat(fd: number, options?: StatOptions): Promise<Stats> {
  statOptionsOf(options);
  return systemAsync(native.fstatAsync(fdOf(fd))).then((facts) => new Stats(facts));
}

export function readFile(
  path: PathLike | number,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer> {
  const settings = optionsOf<ReadFileOptions>(options);
  let bytes: Promise<Uint8Array>;
  if (isFd(path)) {
    bytes = native.readFdAsync(fdOf(path), undefined, null);
  } else {
    const target = pathOf(path);
    bytes = native.readFileAsync(target, flagsOf(settings.flag, "r")).catch((record: object) => {
      throw record instanceof Error ? record : { ...record, path: target };
    });
  }
  return systemAsync(bytes).then((read) => decoded(read, settings.encoding));
}

/** Write each byte of `settings.bytes` to `fd`, and with `settings.flush` force it to the disk. */
async function writeAll(fd: number, settings: WriteFileSettings): Promise<void> {
  let written = 0;
  while (written < settings.bytes.byteLength) {
    written += await systemAsync(native.writeFdAsync(fd, settings.bytes.subarray(written), null));
  }
  if (settings.flush) await systemAsync(native.fsyncAsync(fd));
}

/** Write `data` to `path` with the flags `fallback` when the options give none. */
function writeTo(
  path: PathLike | number,
  data: WriteData,
  options: WriteFileOptions | BufferEncoding | null | undefined,
  fallback: string,
): Promise<void> {
  const settings = writeFileOptionsOf(data, options, fallback);
  if (isFd(path)) return writeAll(fdOf(path), settings);
  return systemAsync(
    native.writeFileAsync(pathOf(path), settings.bytes, settings.flags, settings.mode, settings.flush),
  );
}

export function writeFile(
  path: PathLike | number,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): Promise<void> {
  return writeTo(path, data, options, "w");
}

export function appendFile(
  path: PathLike | number,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): Promise<void> {
  return writeTo(path, data, options, "a");
}

export function open(path: PathLike, flags?: OpenMode, mode?: Mode): Promise<number> {
  return systemAsync(native.openAsync(pathOf(path), flagsOf(flags, "r"), modeOf(mode, 0o666)));
}

export function close(fd: number): Promise<void> {
  return systemAsync(native.closeAsync(fdOf(fd)));
}

/** Read from `fd` into a buffer, in any form of the arguments of `read`: `(buffer, offset, length, position)`. */
export function read(fd: number, ...args: unknown[]): Promise<ReadResult<ArrayBufferView>> {
  const plan = readPlanOf(args);
  const descriptor = fdOf(fd);
  if (plan.length === 0) return Promise.resolve({ bytesRead: 0, buffer: plan.buffer });
  return systemAsync(native.readFdAsync(descriptor, plan.length, plan.position)).then((bytes) => {
    bytesOf(plan.buffer).set(bytes, plan.offset);
    return { bytesRead: bytes.byteLength, buffer: plan.buffer };
  });
}

/** Write to `fd` with one call, in any form of the arguments of `write`: `(buffer, offset, length, position)`. */
export function write(fd: number, data: unknown, ...args: unknown[]): Promise<WriteResult<WriteData>> {
  const plan = writePlanOf([data, ...args]);
  return systemAsync(native.writeFdAsync(fdOf(fd), plan.bytes, plan.position)).then((bytesWritten) => ({
    bytesWritten,
    buffer: data as WriteData,
  }));
}

export function fsync(fd: number): Promise<void> {
  return systemAsync(native.fsyncAsync(fdOf(fd)));
}

export function ftruncate(fd: number, length?: number): Promise<void> {
  return systemAsync(native.ftruncateAsync(fdOf(fd), lengthOf(length)));
}

export function fchmod(fd: number, mode: Mode): Promise<void> {
  return systemAsync(native.fchmodAsync(fdOf(fd), modeOf(mode)));
}

export function futimes(fd: number, atime: number | string | Date, mtime: number | string | Date): Promise<void> {
  const times = [secondsOf(atime, "atime"), secondsOf(mtime, "mtime")] as const;
  return systemAsync(native.futimesAsync(fdOf(fd), ...times));
}

export function truncate(path: PathLike, length?: number): Promise<void> {
  const size = lengthOf(length);
  return systemAsync(native.truncateAsync(pathOf(path), size));
}

export function readdir(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): Promise<ReaddirEntry[]> {
  const target = pathOf(path);
  const settings = readdirOptionsOf(options);
  return systemAsync(native.readdirAsync(target, settings.recursive === true)).then((entries) =>
    readdirResult(target, settings, entries),
  );
}

export function mkdir(
  path: PathLike,
  options?: { recursive?: boolean; mode?: Mode } | Mode,
): Promise<string | undefined> {
  const settings = mkdirOptionsOf(options);
  return systemAsync(native.mkdirAsync(pathOf(path), settings.recursive, settings.mode));
}

export function rmdir(path: PathLike, options?: object): Promise<void> {
  const target = pathOf(path);
  validateRmdirOptions(options);
  return systemAsync(native.rmdirAsync(target));
}

export function unlink(path: PathLike): Promise<void> {
  return systemAsync(native.unlinkAsync(pathOf(path)));
}

export function rm(path: PathLike, options?: RmOptions): Promise<void> {
  const settings = rmOptionsOf(options);
  return systemAsync(native.rmAsync(pathOf(path), settings.recursive, settings.force));
}

export function rename(oldPath: PathLike, newPath: PathLike): Promise<void> {
  return systemAsync(native.renameAsync(pathOf(oldPath, "oldPath"), pathOf(newPath, "newPath")));
}

export function copyFile(source: PathLike, destination: PathLike, mode?: number): Promise<void> {
  const exclusive = (bitsOf(mode) & 1) !== 0;
  return systemAsync(native.copyFileAsync(pathOf(source, "src"), pathOf(destination, "dest"), exclusive));
}

/** The absolute path of `path` without links, in the form of the `realpath` of Node that is made of `lstat` calls. */
export function realpath(path: PathLike, options?: EncodingOptions | BufferEncoding | null): Promise<string | Buffer> {
  const settings = optionsOf<EncodingOptions>(options);
  return systemAsync(native.realpathAsync(pathOf(path), false)).then((real) => encoded(real, settings.encoding));
}

/** The absolute path of `path` without links, in the form of `realpath(3)`. */
export function realpathNative(
  path: PathLike,
  options?: EncodingOptions | BufferEncoding | null,
): Promise<string | Buffer> {
  const settings = optionsOf<EncodingOptions>(options);
  return systemAsync(native.realpathAsync(pathOf(path), true)).then((real) => encoded(real, settings.encoding));
}

export function readlink(path: PathLike, options?: EncodingOptions | BufferEncoding | null): Promise<string | Buffer> {
  const settings = optionsOf<EncodingOptions>(options);
  return systemAsync(native.readlinkAsync(pathOf(path))).then((link) => encoded(link, settings.encoding));
}

export function symlink(target: PathLike, path: PathLike, type?: string | null): Promise<void> {
  validateSymlinkType(type);
  return systemAsync(native.symlinkAsync(pathOf(target, "target"), pathOf(path)));
}

export function link(existingPath: PathLike, newPath: PathLike): Promise<void> {
  return systemAsync(native.linkAsync(pathOf(existingPath, "existingPath"), pathOf(newPath, "newPath")));
}

export function chmod(path: PathLike, mode: Mode): Promise<void> {
  return systemAsync(native.chmodAsync(pathOf(path), modeOf(mode)));
}

export function chown(path: PathLike, uid: number, gid: number): Promise<void> {
  return systemAsync(native.chownAsync(pathOf(path), ownerOf(uid, "uid"), ownerOf(gid, "gid"), true));
}

export function lchown(path: PathLike, uid: number, gid: number): Promise<void> {
  return systemAsync(native.chownAsync(pathOf(path), ownerOf(uid, "uid"), ownerOf(gid, "gid"), false));
}

export function utimes(path: PathLike, atime: number | string | Date, mtime: number | string | Date): Promise<void> {
  const times = [secondsOf(atime), secondsOf(mtime)] as const;
  return systemAsync(native.utimesAsync(pathOf(path), ...times, true));
}

export function lutimes(path: PathLike, atime: number | string | Date, mtime: number | string | Date): Promise<void> {
  const times = [secondsOf(atime), secondsOf(mtime)] as const;
  return systemAsync(native.utimesAsync(pathOf(path), ...times, false));
}

export function mkdtemp(prefix: string, options?: EncodingOptions | BufferEncoding | null): Promise<string | Buffer> {
  const settings = optionsOf<EncodingOptions>(options);
  return systemAsync(native.mkdtempAsync(pathOf(prefix, "prefix"))).then((made) => encoded(made, settings.encoding));
}
