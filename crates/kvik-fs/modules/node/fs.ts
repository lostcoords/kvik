/**
 * The code of `node:fs`: sync operations, callback operations, and `promises`.
 */

import type { ReadFileOptions, StatOptions, WriteFileOptions, WriteResult } from "kvik:internal/fs/async";
import * as operations from "kvik:internal/fs/async";
import type {
  ErrnoError,
  OpenMode,
  PathLike,
  ReaddirEntry,
  ReaddirOptions,
  RmOptions,
  WriteData,
} from "kvik:internal/fs/core";
import {
  bytesOf,
  constants,
  Dirent,
  decoded,
  fdOf,
  flagsOf,
  isFd,
  optionsOf,
  pathOf,
  readdirOptionsOf,
  readdirResult,
  readPlanOf,
  rmError,
  rmOptionsOf,
  Stats,
  statOptionsOf,
  writeFileOptionsOf,
  writePlanOf,
} from "kvik:internal/fs/core";
import { cpSync } from "kvik:internal/fs/cp";
import { Dir, opendir as openDirectory, opendirSync } from "kvik:internal/fs/dir";
import * as native from "kvik:internal/fs/native";
import { createReadStream, createWriteStream, ReadStream, WriteStream } from "kvik:internal/fs/streams";
import { currentFrame, runInFrame } from "kvik:internal/node/context";
import { invalidArgType } from "kvik:internal/node/errors";
import type { Buffer, BufferEncoding } from "node:buffer";
import promises from "node:fs/promises";

export {
  constants,
  cpSync,
  createReadStream,
  createWriteStream,
  Dir,
  Dirent,
  opendirSync,
  promises,
  ReadStream,
  Stats,
  WriteStream,
};

export const {
  accessSync,
  fstatSync,
  openSync,
  closeSync,
  fsyncSync,
  ftruncateSync,
  fchmodSync,
  futimesSync,
  truncateSync,
  mkdirSync,
  rmdirSync,
  unlinkSync,
  renameSync,
  copyFileSync,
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
} = operations.sync;

export interface StatSyncOptions extends StatOptions {
  throwIfNoEntry?: boolean;
}

export function existsSync(path: PathLike): boolean {
  try {
    return native.exists(pathOf(path));
  } catch {
    return false;
  }
}

function facts(path: PathLike, follow: boolean, options?: StatSyncOptions): Stats | undefined {
  const settings = statOptionsOf(options);
  try {
    return new Stats(native.stat(pathOf(path), follow));
  } catch (failure) {
    const error = failure as ErrnoError;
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
    ? native.readFd(fdOf(path), undefined, null)
    : native.readFile(pathOf(path), flagsOf(settings.flag, "r"), false);
  return decoded(bytes, settings.encoding);
}

function writeTo(
  path: PathLike | number,
  data: WriteData,
  options: WriteFileOptions | BufferEncoding | null | undefined,
  fallback: string,
): void {
  const settings = writeFileOptionsOf(data, options, fallback);
  if (!isFd(path)) {
    native.writeFile(pathOf(path), settings.bytes, settings.flags, settings.mode, settings.flush);
    return;
  }
  for (let written = 0; written < settings.bytes.byteLength; ) {
    written += native.writeFd(fdOf(path), settings.bytes.subarray(written), null);
  }
  if (settings.flush) native.fsync(fdOf(path));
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

export function readSync(fd: number, ...args: unknown[]): number {
  if (!ArrayBuffer.isView(args[0])) {
    throw invalidArgType("buffer", "an instance of Buffer, TypedArray, or DataView", args[0]);
  }
  const plan = readPlanOf(args);
  if (plan.length === 0) return 0;
  const bytes = native.readFd(fdOf(fd), plan.length, plan.position);
  bytesOf(plan.buffer).set(bytes, plan.offset);
  return bytes.byteLength;
}

export function writeSync(fd: number, data: unknown, ...args: unknown[]): number {
  const plan = writePlanOf([data, ...args]);
  return native.writeFd(fdOf(fd), plan.bytes, plan.position);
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
  return readdirResult(target, settings, native.readdir(target, settings.recursive === true));
}

export function rmSync(path: PathLike, options?: RmOptions): void {
  const settings = rmOptionsOf(options);
  try {
    native.rm(pathOf(path), settings.recursive, settings.force);
  } catch (failure) {
    throw rmError(failure);
  }
}

type Callback = (error: Error | null, ...values: never[]) => void;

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
    const frame = currentFrame();
    operation(...(args as unknown as A)).then(
      (value) => runInFrame(frame, callback, undefined, [null, ...spread(value)]),
      (error: Error) => runInFrame(frame, callback, undefined, [error]),
    );
  };
  return Object.defineProperty(callbackForm, "name", { value: name });
}

const callbacks = {
  access: callbackOf(operations.access),
  stat: callbackOf(operations.stat),
  lstat: callbackOf(operations.lstat),
  fstat: callbackOf(operations.fstat),
  readFile: callbackOf(operations.readFile),
  writeFile: callbackOf(operations.writeFile),
  appendFile: callbackOf(operations.appendFile),
  open: callbackOf(operations.open),
  close: callbackOf(operations.close),
  read: callbackOf(operations.read, (result) => [result.bytesRead, result.buffer]),
  write: callbackOf(operations.write, (result: WriteResult<WriteData>) => [result.bytesWritten, result.buffer]),
  fsync: callbackOf(operations.fsync),
  ftruncate: callbackOf(operations.ftruncate),
  fchmod: callbackOf(operations.fchmod),
  futimes: callbackOf(operations.futimes),
  truncate: callbackOf(operations.truncate),
  readdir: callbackOf(operations.readdir),
  opendir: callbackOf(openDirectory),
  mkdir: callbackOf(operations.mkdir),
  rmdir: callbackOf(operations.rmdir),
  unlink: callbackOf(operations.unlink),
  rm: callbackOf(operations.rm),
  rename: callbackOf(operations.rename),
  copyFile: callbackOf(operations.copyFile),
  cp: callbackOf(operations.cp),
  realpath: Object.assign(callbackOf(operations.realpath), {
    native: callbackOf(operations.realpathNative, undefined, "realpath"),
  }),
  readlink: callbackOf(operations.readlink),
  symlink: callbackOf(operations.symlink),
  link: callbackOf(operations.link),
  chmod: callbackOf(operations.chmod),
  chown: callbackOf(operations.chown),
  lchown: callbackOf(operations.lchown),
  utimes: callbackOf(operations.utimes),
  lutimes: callbackOf(operations.lutimes),
  mkdtemp: callbackOf(operations.mkdtemp),
};

export const {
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
  opendir,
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
} = callbacks;

/** Pass whether `path` exists to `callback`, as legacy `fs.exists`. */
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
  Dir,
  Dirent,
  promises,
  Stats,
  existsSync,
  statSync,
  lstatSync,
  readFileSync,
  writeFileSync,
  appendFileSync,
  readSync,
  writeSync,
  readdirSync,
  opendirSync,
  rmSync,
  cpSync,
  exists,
  createReadStream,
  createWriteStream,
  ReadStream,
  WriteStream,
  ...operations.sync,
  ...callbacks,
};
