/**
 * Unified sync and async operations for `node:fs` and `node:fs/promises`.
 * Each async operation validates arguments synchronously (so callbacks throw and promises reject).
 */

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
  rmError,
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

export interface ReadFileOptions {
  encoding?: BufferEncoding | null;
  flag?: OpenMode;
}

export interface WriteFileOptions {
  encoding?: BufferEncoding | null;
  mode?: Mode;
  flag?: OpenMode;
  flush?: boolean;
}

export interface StatOptions {
  bigint?: false;
}

export interface EncodingOptions {
  encoding?: BufferEncoding | "buffer" | null;
}

export interface ReadResult<T extends ArrayBufferView> {
  bytesRead: number;
  buffer: T;
}

export interface WriteResult<T> {
  bytesWritten: number;
  buffer: T;
}

interface Paired<A extends unknown[], T> {
  sync: (...args: A) => T;
  async: (...args: A) => Promise<T>;
}

function pair<A extends unknown[], P extends readonly unknown[], R>(
  name: string,
  syncNative: (...args: P) => R,
  asyncNative: (...args: P) => Promise<R>,
  prepare: (...args: A) => readonly [...P],
): Paired<A, R>;
function pair<A extends unknown[], P extends readonly unknown[], R, T>(
  name: string,
  syncNative: (...args: P) => R,
  asyncNative: (...args: P) => Promise<R>,
  prepare: (...args: A) => readonly [...P],
  finish: (value: R) => T,
): Paired<A, T>;
function pair<A extends unknown[], P extends readonly unknown[], R, T = R>(
  name: string,
  syncNative: (...args: P) => R,
  asyncNative: (...args: P) => Promise<R>,
  prepare: (...args: A) => readonly [...P],
  finish?: (value: R) => T,
): Paired<A, T> {
  const sync = (...args: A): T => {
    const raw = syncNative(...(prepare(...args) as unknown as P));
    return finish ? finish(raw) : (raw as unknown as T);
  };
  const async = (...args: A): Promise<T> => {
    const promise = asyncNative(...(prepare(...args) as unknown as P));
    return finish ? promise.then(finish) : (promise as unknown as Promise<T>);
  };
  Object.defineProperty(sync, "name", { value: `${name}Sync` });
  Object.defineProperty(async, "name", { value: name });
  return { sync, async };
}

function encodedPair<A extends [PathLike, (EncodingOptions | BufferEncoding | null)?], P extends readonly unknown[]>(
  name: string,
  syncNative: (...args: P) => string,
  asyncNative: (...args: P) => Promise<string>,
  prepare: (path: PathLike) => readonly [...P],
  syncName = `${name}Sync`,
): Paired<A, string | Buffer> {
  const sync = (path: PathLike, options?: EncodingOptions | BufferEncoding | null): string | Buffer => {
    const settings = optionsOf<EncodingOptions>(options);
    return encoded(syncNative(...(prepare(path) as unknown as P)), settings.encoding);
  };
  const async = (path: PathLike, options?: EncodingOptions | BufferEncoding | null): Promise<string | Buffer> => {
    const settings = optionsOf<EncodingOptions>(options);
    return asyncNative(...(prepare(path) as unknown as P)).then((value) => encoded(value, settings.encoding));
  };
  Object.defineProperty(sync, "name", { value: syncName });
  Object.defineProperty(async, "name", { value: name });
  return { sync, async };
}

const accessPair = pair(
  "access",
  native.access,
  native.accessAsync,
  (path: PathLike, mode?: number) => [pathOf(path), bitsOf(mode)] as const,
);
const fstatPair = pair(
  "fstat",
  native.fstat,
  native.fstatAsync,
  (fd: number, options?: StatOptions) => {
    statOptionsOf(options);
    return [fdOf(fd)] as const;
  },
  (facts) => new Stats(facts),
);
const openPair = pair(
  "open",
  native.open,
  native.openAsync,
  (path: PathLike, flags?: OpenMode, mode?: Mode) => [pathOf(path), flagsOf(flags, "r"), modeOf(mode, 0o666)] as const,
);
const closePair = pair("close", native.close, native.closeAsync, (fd: number) => [fdOf(fd)] as const);
const fsyncPair = pair("fsync", native.fsync, native.fsyncAsync, (fd: number) => [fdOf(fd)] as const);
const ftruncatePair = pair("ftruncate", native.ftruncate, native.ftruncateAsync, (fd: number, length?: number) => {
  const size = lengthOf(length);
  return [fdOf(fd), size] as const;
});
const fchmodPair = pair(
  "fchmod",
  native.fchmod,
  native.fchmodAsync,
  (fd: number, mode: Mode) => [fdOf(fd), modeOf(mode)] as const,
);
const futimesPair = pair(
  "futimes",
  native.futimes,
  native.futimesAsync,
  (fd: number, atime: number | string | Date, mtime: number | string | Date) => {
    const times = [secondsOf(atime, "atime"), secondsOf(mtime, "mtime")] as const;
    return [fdOf(fd), ...times] as const;
  },
);
const truncatePair = pair("truncate", native.truncate, native.truncateAsync, (path: PathLike, length?: number) => {
  const size = lengthOf(length);
  return [pathOf(path), size] as const;
});
const mkdirPair = pair(
  "mkdir",
  native.mkdir,
  native.mkdirAsync,
  (path: PathLike, options?: { recursive?: boolean; mode?: Mode } | Mode) => {
    const settings = mkdirOptionsOf(options);
    return [pathOf(path), settings.recursive, settings.mode] as const;
  },
);
const rmdirPair = pair("rmdir", native.rmdir, native.rmdirAsync, (path: PathLike, options?: object) => {
  const target = pathOf(path);
  validateRmdirOptions(options);
  return [target] as const;
});
const unlinkPair = pair("unlink", native.unlink, native.unlinkAsync, (path: PathLike) => [pathOf(path)] as const);
const renamePair = pair(
  "rename",
  native.rename,
  native.renameAsync,
  (oldPath: PathLike, newPath: PathLike) => [pathOf(oldPath, "oldPath"), pathOf(newPath, "newPath")] as const,
);
const copyFilePair = pair(
  "copyFile",
  native.copyFile,
  native.copyFileAsync,
  (source: PathLike, destination: PathLike, mode?: number) =>
    [pathOf(source, "src"), pathOf(destination, "dest"), (bitsOf(mode) & 1) !== 0] as const,
);
const realpathPair = encodedPair(
  "realpath",
  native.realpath,
  native.realpathAsync,
  (path) => [pathOf(path), false] as const,
);
const realpathNativePair = encodedPair(
  "realpath",
  native.realpath,
  native.realpathAsync,
  (path) => [pathOf(path), true] as const,
  "realpath",
);
const readlinkPair = encodedPair("readlink", native.readlink, native.readlinkAsync, (path) => [pathOf(path)] as const);
const mkdtempPair = encodedPair(
  "mkdtemp",
  native.mkdtemp,
  native.mkdtempAsync,
  (prefix) => [pathOf(prefix, "prefix")] as const,
);
const symlinkPair = pair(
  "symlink",
  native.symlink,
  native.symlinkAsync,
  (target: PathLike, path: PathLike, type?: string | null) => {
    validateSymlinkType(type);
    return [pathOf(target, "target"), pathOf(path)] as const;
  },
);
const linkPair = pair(
  "link",
  native.link,
  native.linkAsync,
  (existingPath: PathLike, newPath: PathLike) =>
    [pathOf(existingPath, "existingPath"), pathOf(newPath, "newPath")] as const,
);
const chmodPair = pair(
  "chmod",
  native.chmod,
  native.chmodAsync,
  (path: PathLike, mode: Mode) => [pathOf(path), modeOf(mode)] as const,
);
const chownPair = pair(
  "chown",
  native.chown,
  native.chownAsync,
  (path: PathLike, uid: number, gid: number) => [pathOf(path), ownerOf(uid, "uid"), ownerOf(gid, "gid"), true] as const,
);
const lchownPair = pair(
  "lchown",
  native.chown,
  native.chownAsync,
  (path: PathLike, uid: number, gid: number) =>
    [pathOf(path), ownerOf(uid, "uid"), ownerOf(gid, "gid"), false] as const,
);
const utimesPair = pair(
  "utimes",
  native.utimes,
  native.utimesAsync,
  (path: PathLike, atime: number | string | Date, mtime: number | string | Date) => {
    const times = [secondsOf(atime), secondsOf(mtime)] as const;
    return [pathOf(path), ...times, true] as const;
  },
);
const lutimesPair = pair(
  "lutimes",
  native.utimes,
  native.utimesAsync,
  (path: PathLike, atime: number | string | Date, mtime: number | string | Date) => {
    const times = [secondsOf(atime), secondsOf(mtime)] as const;
    return [pathOf(path), ...times, false] as const;
  },
);

export const sync = {
  accessSync: accessPair.sync,
  fstatSync: fstatPair.sync,
  openSync: openPair.sync,
  closeSync: closePair.sync,
  fsyncSync: fsyncPair.sync,
  ftruncateSync: ftruncatePair.sync,
  fchmodSync: fchmodPair.sync,
  futimesSync: futimesPair.sync,
  truncateSync: truncatePair.sync,
  mkdirSync: mkdirPair.sync,
  rmdirSync: rmdirPair.sync,
  unlinkSync: unlinkPair.sync,
  renameSync: renamePair.sync,
  copyFileSync: copyFilePair.sync,
  realpathSync: Object.assign(realpathPair.sync, { native: realpathNativePair.sync }),
  readlinkSync: readlinkPair.sync,
  symlinkSync: symlinkPair.sync,
  linkSync: linkPair.sync,
  chmodSync: chmodPair.sync,
  chownSync: chownPair.sync,
  lchownSync: lchownPair.sync,
  utimesSync: utimesPair.sync,
  lutimesSync: lutimesPair.sync,
  mkdtempSync: mkdtempPair.sync as (
    prefix: string,
    options?: EncodingOptions | BufferEncoding | null,
  ) => string | Buffer,
};

export const access = accessPair.async;
export const fstat = fstatPair.async;
export const open = openPair.async;
export const close = closePair.async;
export const fsync = fsyncPair.async;
export const ftruncate = ftruncatePair.async;
export const fchmod = fchmodPair.async;
export const futimes = futimesPair.async;
export const truncate = truncatePair.async;
export const mkdir = mkdirPair.async;
export const rmdir = rmdirPair.async;
export const unlink = unlinkPair.async;
export const rename = renamePair.async;
export const copyFile = copyFilePair.async;
export const realpath = realpathPair.async;
export const realpathNative = realpathNativePair.async;
export const readlink = readlinkPair.async;
export const symlink = symlinkPair.async;
export const link = linkPair.async;
export const chmod = chmodPair.async;
export const chown = chownPair.async;
export const lchown = lchownPair.async;
export const utimes = utimesPair.async;
export const lutimes = lutimesPair.async;
export const mkdtemp = mkdtempPair.async as (
  prefix: string,
  options?: EncodingOptions | BufferEncoding | null,
) => Promise<string | Buffer>;

export function stat(path: PathLike, options?: StatOptions): Promise<Stats> {
  statOptionsOf(options);
  return native.statAsync(pathOf(path), true).then((facts) => new Stats(facts));
}

export function lstat(path: PathLike, options?: StatOptions): Promise<Stats> {
  statOptionsOf(options);
  return native.statAsync(pathOf(path), false).then((facts) => new Stats(facts));
}

export function readFile(
  path: PathLike | number,
  options?: ReadFileOptions | BufferEncoding | null,
): Promise<string | Buffer> {
  const settings = optionsOf<ReadFileOptions>(options);
  const bytes = isFd(path)
    ? native.readFdAsync(fdOf(path), undefined, null)
    : native.readFileAsync(pathOf(path), flagsOf(settings.flag, "r"), true);
  return bytes.then((read) => decoded(read, settings.encoding));
}

async function writeAll(fd: number, settings: WriteFileSettings): Promise<void> {
  let written = 0;
  while (written < settings.bytes.byteLength) {
    written += await native.writeFdAsync(fd, settings.bytes.subarray(written), null);
  }
  if (settings.flush) await native.fsyncAsync(fd);
}

function writeTo(
  path: PathLike | number,
  data: WriteData,
  options: WriteFileOptions | BufferEncoding | null | undefined,
  fallback: string,
): Promise<void> {
  const settings = writeFileOptionsOf(data, options, fallback);
  if (isFd(path)) return writeAll(fdOf(path), settings);
  return native.writeFileAsync(pathOf(path), settings.bytes, settings.flags, settings.mode, settings.flush);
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

export function read(fd: number, ...args: unknown[]): Promise<ReadResult<ArrayBufferView>> {
  const plan = readPlanOf(args);
  const descriptor = fdOf(fd);
  if (plan.length === 0) return Promise.resolve({ bytesRead: 0, buffer: plan.buffer });
  return native.readFdAsync(descriptor, plan.length, plan.position).then((bytes) => {
    bytesOf(plan.buffer).set(bytes, plan.offset);
    return { bytesRead: bytes.byteLength, buffer: plan.buffer };
  });
}

export function write(fd: number, data: unknown, ...args: unknown[]): Promise<WriteResult<WriteData>> {
  const plan = writePlanOf([data, ...args]);
  return native.writeFdAsync(fdOf(fd), plan.bytes, plan.position).then((bytesWritten) => ({
    bytesWritten,
    buffer: data as WriteData,
  }));
}

export function readdir(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): Promise<ReaddirEntry[]> {
  const target = pathOf(path);
  const settings = readdirOptionsOf(options);
  return native
    .readdirAsync(target, settings.recursive === true)
    .then((entries) => readdirResult(target, settings, entries));
}

export function rm(path: PathLike, options?: RmOptions): Promise<void> {
  const settings = rmOptionsOf(options);
  return native.rmAsync(pathOf(path), settings.recursive, settings.force).catch((failure: unknown) => {
    throw rmError(failure);
  });
}
