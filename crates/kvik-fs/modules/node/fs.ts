/**
 * The code of `node:fs`: the sync forms on the natives, the callback forms on the operations of
 * `kvik:internal/fs/async`, and `promises`. Its declaration is `types/fs.d.ts`.
 */

import type { CodedError } from "kvik:internal/errors";
import { invalidArgType, system, systemError } from "kvik:internal/errors";
import type { MkdirOptions, ReadFileOptions, StatOptions, WriteFileOptions } from "kvik:internal/fs/async";
import * as operations from "kvik:internal/fs/async";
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
  constants,
  copyError,
  Dirent,
  decoded,
  directoryError,
  fdOf,
  flagsOf,
  isFd,
  modeOf,
  optionsOf,
  pathOf,
  positionOf,
  readdirSync as readEntries,
  Stats,
  secondsOf,
} from "kvik:internal/fs/core";
import * as native from "kvik:internal/fs/native";
import type { Buffer, BufferEncoding } from "node:buffer";
import * as promises from "node:fs/promises";

export { constants, Dirent, promises, Stats };

export const F_OK: number = constants.F_OK ?? 0;
export const R_OK: number = constants.R_OK ?? 4;
export const W_OK: number = constants.W_OK ?? 2;
export const X_OK: number = constants.X_OK ?? 1;

export function accessSync(path: PathLike, mode?: number): void {
  system(() => native.access(pathOf(path), accessMode(mode)));
}

export function existsSync(path: PathLike): boolean {
  try {
    native.access(pathOf(path), F_OK);
    return true;
  } catch {
    return false;
  }
}

/** The options of `statSync` and `lstatSync`. */
export interface StatSyncOptions extends StatOptions {
  throwIfNoEntry?: boolean;
}

/** The facts of `path`, or `undefined` for a missing path when `throwIfNoEntry` is `false`. */
function facts(path: PathLike, follow: boolean, options?: StatSyncOptions): Stats | undefined {
  const target = pathOf(path);
  try {
    return new Stats(native.stat(target, follow));
  } catch (failure) {
    const error = systemError(failure) as CodedError;
    if (options?.throwIfNoEntry === false && (error.code === "ENOENT" || error.code === "ENOTDIR")) return undefined;
    throw error;
  }
}

export function statSync(path: PathLike, options?: StatSyncOptions): Stats | undefined {
  return facts(path, true, options);
}

export function lstatSync(path: PathLike, options?: StatSyncOptions): Stats | undefined {
  return facts(path, false, options);
}

export function fstatSync(fd: number, _options?: StatOptions): Stats {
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
  const bytes = isFd(path)
    ? system(() => native.readFd(fdOf(path), undefined, null))
    : system(() => native.readFile(pathOf(path), flagsOf(settings.flag, "r")));
  return decoded(bytes, settings.encoding);
}

/** Write each byte of `bytes` to `fd`. */
function writeAllSync(fd: number, bytes: Uint8Array): void {
  let written = 0;
  while (written < bytes.byteLength) {
    written += system(() => native.writeFd(fd, bytes.subarray(written), null));
  }
}

/** Write `data` to `path` with the flags `fallback` when the options give none. */
function writeTo(
  path: PathLike | number,
  data: WriteData,
  options: WriteFileOptions | BufferEncoding | null | undefined,
  fallback: string,
): void {
  const settings = optionsOf<WriteFileOptions>(options);
  const bytes = bytesOf(data, settings.encoding);
  if (isFd(path)) {
    writeAllSync(fdOf(path), bytes);
    return;
  }
  const target = pathOf(path);
  system(() => native.writeFile(target, bytes, flagsOf(settings.flag, fallback), modeOf(settings.mode, 0o666)));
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
  const target = pathOf(path);
  return system(() => native.open(target, flagsOf(flags, "r"), modeOf(mode, 0o666)));
}

export function closeSync(fd: number): void {
  system(() => native.close(fdOf(fd)));
}

/** The options of `readSync` as an object. */
export interface ReadSyncOptions {
  offset?: number;
  length?: number;
  position?: number | bigint | null;
}

export function readSync(
  fd: number,
  buffer: ArrayBufferView,
  offsetOrOptions?: number | ReadSyncOptions,
  length?: number,
  position?: number | bigint | null,
): number {
  const settings =
    typeof offsetOrOptions === "object" ? offsetOrOptions : { offset: offsetOrOptions, length, position };
  const target = bytesOf(buffer);
  const offset = settings.offset ?? 0;
  const count = settings.length ?? target.byteLength - offset;
  const at = positionOf(settings.position);
  const bytes = system(() => native.readFd(fdOf(fd), count, at));
  target.set(bytes, offset);
  return bytes.byteLength;
}

export function writeSync(
  fd: number,
  data: WriteData,
  offsetOrPosition?: number | null,
  lengthOrEncoding?: number | BufferEncoding | null,
  position?: number | null,
): number {
  if (typeof data === "string") {
    const bytes = bytesOf(data, typeof lengthOrEncoding === "string" ? lengthOrEncoding : undefined);
    return system(() => native.writeFd(fdOf(fd), bytes, positionOf(offsetOrPosition)));
  }
  const offset = offsetOrPosition ?? 0;
  const bytes = bytesOf(data);
  const end = typeof lengthOrEncoding === "number" ? offset + lengthOrEncoding : undefined;
  return system(() => native.writeFd(fdOf(fd), bytes.subarray(offset, end), positionOf(position)));
}

export function fsyncSync(fd: number): void {
  system(() => native.fsync(fdOf(fd)));
}

export function ftruncateSync(fd: number, length = 0): void {
  system(() => native.ftruncate(fdOf(fd), length));
}

export function fchmodSync(fd: number, mode: Mode): void {
  system(() => native.fchmod(fdOf(fd), modeOf(mode, 0)));
}

export function futimesSync(fd: number, atime: number | string | Date, mtime: number | string | Date): void {
  system(() => native.futimes(fdOf(fd), secondsOf(atime, "atime"), secondsOf(mtime, "mtime")));
}

export function truncateSync(path: PathLike, length = 0): void {
  const target = pathOf(path);
  system(() => native.truncate(target, length));
}

export function readdirSync(path: PathLike, options: ReaddirOptions & { withFileTypes: true }): Dirent[];
export function readdirSync(
  path: PathLike,
  options?: { encoding?: BufferEncoding | null; withFileTypes?: false; recursive?: boolean } | BufferEncoding | null,
): string[];
export function readdirSync(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): ReaddirEntry[];
export function readdirSync(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): ReaddirEntry[] {
  const target = pathOf(path);
  return system(() => readEntries(target, optionsOf<ReaddirOptions>(options)));
}

export function mkdirSync(path: PathLike, options?: MkdirOptions | Mode): string | undefined {
  const settings = typeof options === "object" && options !== null ? options : { mode: options };
  const target = pathOf(path);
  return system(() => native.mkdir(target, settings.recursive === true, modeOf(settings.mode, 0o777)));
}

export function rmdirSync(path: PathLike, _options?: object): void {
  const target = pathOf(path);
  system(() => native.rmdir(target));
}

export function unlinkSync(path: PathLike): void {
  const target = pathOf(path);
  system(() => native.unlink(target));
}

export function rmSync(path: PathLike, options?: RmOptions): void {
  const target = pathOf(path);
  let found: Stats;
  try {
    found = new Stats(native.stat(target, false));
  } catch (failure) {
    const error = systemError(failure) as CodedError;
    if (options?.force === true && error.code === "ENOENT") return;
    throw error;
  }
  if (found.isDirectory() && options?.recursive !== true) throw directoryError(target);
  system(() => native.rmTree(target));
}

export function renameSync(oldPath: PathLike, newPath: PathLike): void {
  const source = pathOf(oldPath, "oldPath");
  const destination = pathOf(newPath, "newPath");
  system(() => native.rename(source, destination));
}

export function copyFileSync(source: PathLike, destination: PathLike, mode?: number): void {
  const from = pathOf(source, "src");
  const to = pathOf(destination, "dest");
  system(() => native.copyFile(from, to, (modeOf(mode, 0) & 1) !== 0));
}

/** Copy `source` to `destination`, as `cpSync` of Node does. */
function copySync(source: string, destination: string, options: CopyOptions): void {
  if (options.filter !== undefined && options.filter(source, destination) !== true) return;
  const from = new Stats(system(() => native.stat(source, false)));
  if (from.isDirectory()) {
    if (options.recursive !== true) {
      throw copyError("ERR_FS_EISDIR", `Recursive option is required to copy a directory: ${source}`);
    }
    system(() => native.mkdir(destination, true, from.mode & 0o7777));
    for (const entry of system(() => native.readdir(source))) {
      copySync(`${source}/${entry.name}`, `${destination}/${entry.name}`, options);
    }
    return;
  }
  const exists = facts(destination, false, { throwIfNoEntry: false }) !== undefined;
  if (exists && options.force === false) {
    if (options.errorOnExist === true) {
      throw copyError("ERR_FS_CP_EEXIST", `Target already exists: cp returned EEXIST (${destination} already exists)`);
    }
    return;
  }
  if (from.isSymbolicLink()) {
    if (exists) system(() => native.unlink(destination));
    system(() => native.symlink(native.readlink(source), destination));
    return;
  }
  system(() => native.copyFile(source, destination, false));
  if (options.preserveTimestamps === true) {
    system(() => native.utimes(destination, from.atimeMs / 1000, from.mtimeMs / 1000, true));
  }
}

export function cpSync(source: PathLike, destination: PathLike, options?: CopyOptions): void {
  copySync(pathOf(source, "src"), pathOf(destination, "dest"), options ?? {});
}

export function realpathSync(
  path: PathLike,
  options?: { encoding?: BufferEncoding | "buffer" | null } | BufferEncoding | null,
): string | Uint8Array {
  const target = pathOf(path);
  const real = system(() => native.realpath(target));
  const settings = optionsOf<{ encoding?: BufferEncoding | "buffer" | null }>(options);
  return settings.encoding === "buffer" ? decoded(new TextEncoder().encode(real), "buffer") : real;
}

export function readlinkSync(path: PathLike, _options?: object | string | null): string {
  const target = pathOf(path);
  return system(() => native.readlink(target));
}

export function symlinkSync(target: PathLike, path: PathLike, _type?: string | null): void {
  const to = pathOf(target, "target");
  const at = pathOf(path);
  system(() => native.symlink(to, at));
}

export function linkSync(existingPath: PathLike, newPath: PathLike): void {
  const existing = pathOf(existingPath, "existingPath");
  const at = pathOf(newPath, "newPath");
  system(() => native.link(existing, at));
}

export function chmodSync(path: PathLike, mode: Mode): void {
  const target = pathOf(path);
  system(() => native.chmod(target, modeOf(mode, 0)));
}

export function chownSync(path: PathLike, uid: number, gid: number): void {
  const target = pathOf(path);
  system(() => native.chown(target, uid, gid, true));
}

export function lchownSync(path: PathLike, uid: number, gid: number): void {
  const target = pathOf(path);
  system(() => native.chown(target, uid, gid, false));
}

export function utimesSync(path: PathLike, atime: number | string | Date, mtime: number | string | Date): void {
  const target = pathOf(path);
  system(() => native.utimes(target, secondsOf(atime, "atime"), secondsOf(mtime, "mtime"), true));
}

export function lutimesSync(path: PathLike, atime: number | string | Date, mtime: number | string | Date): void {
  const target = pathOf(path);
  system(() => native.utimes(target, secondsOf(atime, "atime"), secondsOf(mtime, "mtime"), false));
}

export function mkdtempSync(prefix: string, _options?: object | string | null): string {
  const target = pathOf(prefix, "prefix");
  return system(() => native.mkdtemp(target));
}

/** The callback of an operation: an error, or `null` and the values. A declared callback takes typed values. */
type Callback = (error: Error | null, ...values: never[]) => void;

/**
 * The callback form of `operation`: its last argument is the callback, which gets `null` and the values, or the
 * error. A bad argument throws, as in Node.
 *
 * @param operation An operation of `kvik:internal/fs/async`.
 * @param required The count of the arguments before the optional ones: a call with no more has no callback.
 * @param spread The values of the callback from the value of the operation. The default is the value.
 * @returns The function.
 */
function callbackOf<A extends unknown[], T>(
  operation: (...args: A) => Promise<T>,
  required = 1,
  spread: (value: T) => unknown[] = (value) => (value === undefined ? [] : [value]),
): (...args: [...unknown[], Callback]) => void {
  return (...args) => {
    const callback = (args.length > required ? args.pop() : undefined) as (
      error: Error | null,
      ...values: unknown[]
    ) => void;
    if (typeof callback !== "function") throw invalidArgType("cb", "of type function", callback);
    operation(...(args as unknown as A)).then(
      (value) => callback(null, ...spread(value)),
      (error: Error) => callback(error),
    );
  };
}

export const access = callbackOf(operations.access);
export const stat = callbackOf(operations.stat);
export const lstat = callbackOf(operations.lstat);
export const fstat = callbackOf(operations.fstat);
export const readFile = callbackOf(operations.readFile);
export const writeFile = callbackOf(operations.writeFile, 2);
export const appendFile = callbackOf(operations.appendFile, 2);
export const open = callbackOf(operations.open);
export const close = callbackOf(operations.close);
export const read = callbackOf(operations.read, 2, (result) => [result.bytesRead, result.buffer]);
export const write = callbackOf(operations.writeData, 2, (result) => [result.bytesWritten, result.buffer]);
export const fsync = callbackOf(operations.fsync);
export const ftruncate = callbackOf(operations.ftruncate);
export const fchmod = callbackOf(operations.fchmod, 2);
export const futimes = callbackOf(operations.futimes, 3);
export const truncate = callbackOf(operations.truncate);
export const readdir = callbackOf(operations.readdir);
export const mkdir = callbackOf(operations.mkdir);
export const rmdir = callbackOf(operations.rmdir);
export const unlink = callbackOf(operations.unlink);
export const rm = callbackOf(operations.rm);
export const rename = callbackOf(operations.rename, 2);
export const copyFile = callbackOf(operations.copyFile, 2);
export const cp = callbackOf(operations.cp, 2);
export const realpath = callbackOf(operations.realpath);
export const readlink = callbackOf(operations.readlink);
export const symlink = callbackOf(operations.symlink, 2);
export const link = callbackOf(operations.link, 2);
export const chmod = callbackOf(operations.chmod, 2);
export const chown = callbackOf(operations.chown, 3);
export const lchown = callbackOf(operations.lchown, 3);
export const utimes = callbackOf(operations.utimes, 3);
export const lutimes = callbackOf(operations.lutimes, 3);
export const mkdtemp = callbackOf(operations.mkdtemp);

/** `callback` gets whether `path` exists, as the old `fs.exists` of Node. */
export function exists(path: PathLike, callback: (exists: boolean) => void): void {
  operations.access(path).then(
    () => callback(true),
    () => callback(false),
  );
}

export default {
  constants,
  Dirent,
  promises,
  Stats,
  F_OK,
  R_OK,
  W_OK,
  X_OK,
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
