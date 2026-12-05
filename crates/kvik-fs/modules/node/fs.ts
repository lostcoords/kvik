/**
 * The code of `node:fs`: the sync forms on the natives, the callback forms on the operations of
 * `kvik:internal/fs/async`, and `promises`. Its declaration is `types/fs.d.ts`.
 */

import type { ErrnoError } from "kvik:internal/errors";
import { system, systemError } from "kvik:internal/errors";
import type {
  EncodingOptions,
  ReadFileOptions,
  StatOptions,
  WriteFileOptions,
  WriteResult,
} from "kvik:internal/fs/async";
import * as operations from "kvik:internal/fs/async";
import type {
  Mode,
  OpenMode,
  PathLike,
  ReaddirEntry,
  ReaddirOptions,
  RmOptions,
  WriteData,
} from "kvik:internal/fs/core";
import {
  bitsOf,
  bytesOf,
  constants,
  Dirent,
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
import { cpSync } from "kvik:internal/fs/cp";
import * as native from "kvik:internal/fs/native";
import { invalidArgType } from "kvik:internal/node/errors";
import type { Buffer, BufferEncoding } from "node:buffer";
import promises from "node:fs/promises";

export { constants, cpSync, Dirent, promises, Stats };

export function accessSync(path: PathLike, mode?: number): void {
  system(() => native.access(pathOf(path), bitsOf(mode)));
}

export function existsSync(path: PathLike): boolean {
  try {
    native.access(pathOf(path), 0);
    return true;
  } catch {
    return false;
  }
}

/** The options of `statSync` and `lstatSync`. */
export interface StatSyncOptions extends StatOptions {
  throwIfNoEntry?: boolean;
}

/**
 * The facts of `path`, or `undefined` for a path that is missing when `throwIfNoEntry` is `false`. As in Node, `stat`
 * also counts a part of the path that is no directory as missing, and `lstat` does not.
 */
function facts(path: PathLike, follow: boolean, options?: StatSyncOptions): Stats | undefined {
  const settings = statOptionsOf(options);
  try {
    return new Stats(native.stat(pathOf(path), follow));
  } catch (failure) {
    const error = systemError(failure) as ErrnoError;
    if (!settings.throwIfNoEntry && (error.code === "ENOENT" || (follow && error.code === "ENOTDIR"))) return undefined;
    throw error;
  }
}

export function statSync(path: PathLike, options?: StatSyncOptions): Stats | undefined {
  return facts(path, true, options);
}

export function lstatSync(path: PathLike, options?: StatSyncOptions): Stats | undefined {
  return facts(path, false, options);
}

export function fstatSync(fd: number, options?: StatOptions): Stats {
  statOptionsOf(options);
  return new Stats(system(() => native.fstat(fdOf(fd))));
}

export function readFileSync(
  path: PathLike | number,
  options: BufferEncoding | { encoding: BufferEncoding; flag?: OpenMode },
): string;
export function readFileSync(path: PathLike | number, options?: { encoding?: null; flag?: OpenMode } | null): Buffer;
export function readFileSync(
  path: PathLike | number,
  options?: ReadFileOptions | BufferEncoding | null,
): string | Buffer;
export function readFileSync(
  path: PathLike | number,
  options?: ReadFileOptions | BufferEncoding | null,
): string | Buffer {
  const settings = optionsOf<ReadFileOptions>(options);
  const bytes = system(() =>
    isFd(path)
      ? native.readFd(fdOf(path), undefined, null)
      : native.readFile(pathOf(path), flagsOf(settings.flag, "r")),
  );
  return decoded(bytes, settings.encoding);
}

/** Write `data` to `path` with the flags `fallback` when the options give none. */
function writeTo(
  path: PathLike | number,
  data: WriteData,
  options: WriteFileOptions | BufferEncoding | null | undefined,
  fallback: string,
): void {
  const settings = writeFileOptionsOf(data, options, fallback);
  if (!isFd(path)) {
    system(() => native.writeFile(pathOf(path), settings.bytes, settings.flags, settings.mode, settings.flush));
    return;
  }
  for (let written = 0; written < settings.bytes.byteLength; ) {
    written += system(() => native.writeFd(fdOf(path), settings.bytes.subarray(written), null));
  }
  if (settings.flush) system(() => native.fsync(fdOf(path)));
}

export function writeFileSync(
  path: PathLike | number,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): void {
  writeTo(path, data, options, "w");
}

export function appendFileSync(
  path: PathLike | number,
  data: WriteData,
  options?: WriteFileOptions | BufferEncoding | null,
): void {
  writeTo(path, data, options, "a");
}

export function openSync(path: PathLike, flags?: OpenMode, mode?: Mode): number {
  return system(() => native.open(pathOf(path), flagsOf(flags, "r"), modeOf(mode, 0o666)));
}

export function closeSync(fd: number): void {
  system(() => native.close(fdOf(fd)));
}

export function readSync(fd: number, ...args: unknown[]): number {
  if (!ArrayBuffer.isView(args[0])) {
    throw invalidArgType("buffer", "an instance of Buffer, TypedArray, or DataView", args[0]);
  }
  const plan = readPlanOf(args);
  if (plan.length === 0) return 0;
  const bytes = system(() => native.readFd(fdOf(fd), plan.length, plan.position));
  bytesOf(plan.buffer).set(bytes, plan.offset);
  return bytes.byteLength;
}

export function writeSync(fd: number, data: unknown, ...args: unknown[]): number {
  const plan = writePlanOf([data, ...args]);
  return system(() => native.writeFd(fdOf(fd), plan.bytes, plan.position));
}

export function fsyncSync(fd: number): void {
  system(() => native.fsync(fdOf(fd)));
}

export function ftruncateSync(fd: number, length?: number): void {
  const size = lengthOf(length);
  system(() => native.ftruncate(fdOf(fd), size));
}

export function fchmodSync(fd: number, mode: Mode): void {
  system(() => native.fchmod(fdOf(fd), modeOf(mode)));
}

export function futimesSync(fd: number, atime: number | string | Date, mtime: number | string | Date): void {
  const times = [secondsOf(atime, "atime"), secondsOf(mtime, "mtime")] as const;
  system(() => native.futimes(fdOf(fd), ...times));
}

export function truncateSync(path: PathLike, length?: number): void {
  const size = lengthOf(length);
  system(() => native.truncate(pathOf(path), size));
}

export function readdirSync(path: PathLike, options: ReaddirOptions & { withFileTypes: true }): Dirent[];
export function readdirSync(
  path: PathLike,
  options?: { encoding?: BufferEncoding | null; withFileTypes?: false; recursive?: boolean } | BufferEncoding | null,
): string[];
export function readdirSync(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): ReaddirEntry[];
export function readdirSync(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): ReaddirEntry[] {
  const target = pathOf(path);
  const settings = readdirOptionsOf(options);
  return readdirResult(
    target,
    settings,
    system(() => native.readdir(target, settings.recursive === true)),
  );
}

export function mkdirSync(path: PathLike, options?: { recursive?: boolean; mode?: Mode } | Mode): string | undefined {
  const settings = mkdirOptionsOf(options);
  return system(() => native.mkdir(pathOf(path), settings.recursive, settings.mode));
}

export function rmdirSync(path: PathLike, options?: object): void {
  const target = pathOf(path);
  validateRmdirOptions(options);
  system(() => native.rmdir(target));
}

export function unlinkSync(path: PathLike): void {
  system(() => native.unlink(pathOf(path)));
}

export function rmSync(path: PathLike, options?: RmOptions): void {
  const settings = rmOptionsOf(options);
  system(() => native.rm(pathOf(path), settings.recursive, settings.force));
}

export function renameSync(oldPath: PathLike, newPath: PathLike): void {
  system(() => native.rename(pathOf(oldPath, "oldPath"), pathOf(newPath, "newPath")));
}

export function copyFileSync(source: PathLike, destination: PathLike, mode?: number): void {
  const exclusive = (bitsOf(mode) & 1) !== 0;
  system(() => native.copyFile(pathOf(source, "src"), pathOf(destination, "dest"), exclusive));
}

/** The `realpathSync` of Node, which names `lstat` in a failure, and its `native` form, which names `realpath`. */
export const realpathSync = Object.assign(
  function realpathSync(path: PathLike, options?: EncodingOptions | BufferEncoding | null): string | Buffer {
    const settings = optionsOf<EncodingOptions>(options);
    return encoded(
      system(() => native.realpath(pathOf(path), false)),
      settings.encoding,
    );
  },
  {
    native: function realpath(path: PathLike, options?: EncodingOptions | BufferEncoding | null): string | Buffer {
      const settings = optionsOf<EncodingOptions>(options);
      return encoded(
        system(() => native.realpath(pathOf(path), true)),
        settings.encoding,
      );
    },
  },
);

export function readlinkSync(path: PathLike, options?: EncodingOptions | BufferEncoding | null): string | Buffer {
  const settings = optionsOf<EncodingOptions>(options);
  return encoded(
    system(() => native.readlink(pathOf(path))),
    settings.encoding,
  );
}

export function symlinkSync(target: PathLike, path: PathLike, type?: string | null): void {
  validateSymlinkType(type);
  system(() => native.symlink(pathOf(target, "target"), pathOf(path)));
}

export function linkSync(existingPath: PathLike, newPath: PathLike): void {
  system(() => native.link(pathOf(existingPath, "existingPath"), pathOf(newPath, "newPath")));
}

export function chmodSync(path: PathLike, mode: Mode): void {
  system(() => native.chmod(pathOf(path), modeOf(mode)));
}

export function chownSync(path: PathLike, uid: number, gid: number): void {
  system(() => native.chown(pathOf(path), ownerOf(uid, "uid"), ownerOf(gid, "gid"), true));
}

export function lchownSync(path: PathLike, uid: number, gid: number): void {
  system(() => native.chown(pathOf(path), ownerOf(uid, "uid"), ownerOf(gid, "gid"), false));
}

export function utimesSync(path: PathLike, atime: number | string | Date, mtime: number | string | Date): void {
  const times = [secondsOf(atime), secondsOf(mtime)] as const;
  system(() => native.utimes(pathOf(path), ...times, true));
}

export function lutimesSync(path: PathLike, atime: number | string | Date, mtime: number | string | Date): void {
  const times = [secondsOf(atime), secondsOf(mtime)] as const;
  system(() => native.utimes(pathOf(path), ...times, false));
}

export function mkdtempSync(prefix: string, options?: EncodingOptions | BufferEncoding | null): string | Buffer {
  const settings = optionsOf<EncodingOptions>(options);
  return encoded(
    system(() => native.mkdtemp(pathOf(prefix, "prefix"))),
    settings.encoding,
  );
}

/** The callback of an operation: an error, or `null` and the values. A declared callback takes typed values. */
type Callback = (error: Error | null, ...values: never[]) => void;

/**
 * The callback form of `operation`: its last argument is the callback, which gets `null` and the values, or the
 * error. A bad argument throws, as in Node, and so does a call without a callback, which reports `undefined` for a call
 * with the first argument only.
 *
 * @param operation An operation of `kvik:internal/fs/async`.
 * @param spread The values of the callback from the value of the operation. The default is the value.
 * @param name The name of the function. The default is the name of `operation`.
 * @returns The function.
 */
function callbackOf<A extends unknown[], T>(
  operation: (...args: A) => Promise<T>,
  spread: (value: T) => unknown[] = (value) => (value === undefined ? [] : [value]),
  name = operation.name,
): (...args: [...unknown[], Callback]) => void {
  const callbackForm = (...args: [...unknown[], Callback]) => {
    const callback = args.pop() as (error: Error | null, ...values: unknown[]) => void;
    if (typeof callback !== "function") {
      throw invalidArgType("cb", "of type function", args.length > 0 ? callback : undefined);
    }
    operation(...(args as unknown as A)).then(
      (value) => callback(null, ...spread(value)),
      (error: Error) => callback(error),
    );
  };
  return Object.defineProperty(callbackForm, "name", { value: name });
}

export const access = callbackOf(operations.access);
export const stat = callbackOf(operations.stat);
export const lstat = callbackOf(operations.lstat);
export const fstat = callbackOf(operations.fstat);
export const readFile = callbackOf(operations.readFile);
export const writeFile = callbackOf(operations.writeFile);
export const appendFile = callbackOf(operations.appendFile);
export const open = callbackOf(operations.open);
export const close = callbackOf(operations.close);
export const read = callbackOf(operations.read, (result) => [result.bytesRead, result.buffer]);
export const write = callbackOf(operations.write, (result: WriteResult<WriteData>) => [
  result.bytesWritten,
  result.buffer,
]);
export const fsync = callbackOf(operations.fsync);
export const ftruncate = callbackOf(operations.ftruncate);
export const fchmod = callbackOf(operations.fchmod);
export const futimes = callbackOf(operations.futimes);
export const truncate = callbackOf(operations.truncate);
export const readdir = callbackOf(operations.readdir);
export const mkdir = callbackOf(operations.mkdir);
export const rmdir = callbackOf(operations.rmdir);
export const unlink = callbackOf(operations.unlink);
export const rm = callbackOf(operations.rm);
export const rename = callbackOf(operations.rename);
export const copyFile = callbackOf(operations.copyFile);
export const cp = callbackOf(operations.cp);
export const realpath = Object.assign(callbackOf(operations.realpath), {
  native: callbackOf(operations.realpathNative, undefined, "realpath"),
});
export const readlink = callbackOf(operations.readlink);
export const symlink = callbackOf(operations.symlink);
export const link = callbackOf(operations.link);
export const chmod = callbackOf(operations.chmod);
export const chown = callbackOf(operations.chown);
export const lchown = callbackOf(operations.lchown);
export const utimes = callbackOf(operations.utimes);
export const lutimes = callbackOf(operations.lutimes);
export const mkdtemp = callbackOf(operations.mkdtemp);

/** `callback` gets whether `path` exists, as the old `fs.exists` of Node. A bad path is a path that does not exist. */
export function exists(path: PathLike, callback: (exists: boolean) => void): void {
  if (typeof callback !== "function") throw invalidArgType("cb", "of type function", callback);
  try {
    operations.access(path).then(
      () => callback(true),
      () => callback(false),
    );
  } catch {
    callback(false);
  }
}

export default {
  constants,
  Dirent,
  promises,
  Stats,
  accessSync,
  existsSync,
  statSync,
  lstatSync,
  fstatSync,
  readFileSync,
  writeFileSync,
  appendFileSync,
  openSync,
  closeSync,
  readSync,
  writeSync,
  fsyncSync,
  ftruncateSync,
  fchmodSync,
  futimesSync,
  truncateSync,
  readdirSync,
  mkdirSync,
  rmdirSync,
  unlinkSync,
  rmSync,
  renameSync,
  copyFileSync,
  cpSync,
  realpathSync,
  readlinkSync,
  symlinkSync,
  linkSync,
  chmodSync,
  chownSync,
  lchownSync,
  utimesSync,
  lutimesSync,
  mkdtempSync,
  access,
  stat,
  lstat,
  fstat,
  readFile,
  writeFile,
  appendFile,
  open,
  close,
  read,
  write,
  fsync,
  ftruncate,
  fchmod,
  futimes,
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
  exists,
};
