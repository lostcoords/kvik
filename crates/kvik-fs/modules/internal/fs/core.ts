/**
 * Shared argument checks, flags, `Stats`, `Dirent`, and `read`/`write` plans for `node:fs` and `node:fs/promises`.
 */

import * as native from "kvik:internal/fs/native";
import { invalidArgType, invalidArgValue, outOfRange } from "kvik:internal/node/errors";
import { validateInteger, validateObject } from "kvik:internal/node/validators";
import type { BufferEncoding } from "node:buffer";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";

export interface StatsFields<T = number> {
  readonly dev: T;
  readonly ino: T;
  readonly mode: T;
  readonly nlink: T;
  readonly uid: T;
  readonly gid: T;
  readonly rdev: T;
  readonly size: T;
  readonly blksize: T;
  readonly blocks: T;
  readonly atimeMs: T;
  readonly mtimeMs: T;
  readonly ctimeMs: T;
  readonly birthtimeMs: T;
  readonly atime: Date;
  readonly mtime: Date;
  readonly ctime: Date;
  readonly birthtime: Date;
  readonly atimeNs?: bigint;
  readonly mtimeNs?: bigint;
  readonly ctimeNs?: bigint;
  readonly birthtimeNs?: bigint;
}

export type PathLike = string | Uint8Array | URL;
export type OpenMode = string | number;
export type Mode = number | string;
export type WriteData = string | ArrayBufferView;
export type ReaddirEntry = string | Buffer | Dirent<string | Buffer>;

const S_IFMT = 0o17_0000;

/** The constants of the system: `open(2)` flags, `access(2)` bits, and file types. */
export const constants: Readonly<Record<string, number>> = Object.freeze({
  ...native.constants(),
  UV_FS_O_FILEMAP: 0,
  UV_FS_O_TEMPORARY: 0,
  UV_FS_O_SHORT_LIVED: 0,
  UV_FS_O_SEQUENTIAL: 0,
  UV_FS_O_RANDOM: 0,
  UV_FS_SYMLINK_DIR: 1,
  UV_FS_SYMLINK_JUNCTION: 2,
  UV_DIRENT_UNKNOWN: 0,
  UV_DIRENT_FILE: 1,
  UV_DIRENT_DIR: 2,
  UV_DIRENT_LINK: 3,
  UV_DIRENT_FIFO: 4,
  UV_DIRENT_SOCKET: 5,
  UV_DIRENT_CHAR: 6,
  UV_DIRENT_BLOCK: 7,
  S_IFMT,
  S_IFREG: 0o10_0000,
  S_IFDIR: 0o4_0000,
  S_IFCHR: 0o2_0000,
  S_IFBLK: 0o6_0000,
  S_IFIFO: 0o1_0000,
  S_IFLNK: 0o12_0000,
  S_IFSOCK: 0o14_0000,
  S_IRWXU: 0o700,
  S_IRUSR: 0o400,
  S_IWUSR: 0o200,
  S_IXUSR: 0o100,
  S_IRWXG: 0o70,
  S_IRGRP: 0o40,
  S_IWGRP: 0o20,
  S_IXGRP: 0o10,
  S_IRWXO: 0o7,
  S_IROTH: 0o4,
  S_IWOTH: 0o2,
  S_IXOTH: 0o1,
  UV_FS_COPYFILE_EXCL: 1,
  COPYFILE_EXCL: 1,
  UV_FS_COPYFILE_FICLONE: 2,
  COPYFILE_FICLONE: 2,
  UV_FS_COPYFILE_FICLONE_FORCE: 4,
  COPYFILE_FICLONE_FORCE: 4,
});

/** Convert a `PathLike` value to a path string without null bytes. */
export function pathOf(value: unknown, name = "path"): string {
  let path: string;
  if (typeof value === "string") path = value;
  else if (value instanceof Uint8Array) path = Buffer.from(value.buffer, value.byteOffset, value.byteLength).toString();
  else if (value instanceof URL) path = fileURLToPath(value);
  else throw invalidArgType(name, "of type string or an instance of Buffer or URL", value);
  if (path.includes("\u0000")) {
    throw invalidArgValue(name, path, "must be a string, Uint8Array, or URL without null bytes");
  }
  return path;
}

/** Validate a file descriptor number. */
export function fdOf(value: unknown): number {
  validateInteger(value, "fd", 0, 2_147_483_647);
  return value + 0;
}

/** Whether `value` is a 32-bit integer file descriptor. */
export function isFd(value: unknown): value is number {
  return typeof value === "number" && (value | 0) === value;
}

const FLAGS: Readonly<Record<string, number>> = (() => {
  const raw = native.constants();
  const rdonly = raw.O_RDONLY ?? 0;
  const rdwr = raw.O_RDWR ?? 0;
  const wronly = raw.O_WRONLY ?? 0;
  const creat = raw.O_CREAT ?? 0;
  const excl = raw.O_EXCL ?? 0;
  const trunc = raw.O_TRUNC ?? 0;
  const append = raw.O_APPEND ?? 0;
  const sync = raw.O_SYNC ?? 0;
  const write = trunc | creat | wronly;
  const writeRead = trunc | creat | rdwr;
  const add = append | creat | wronly;
  const addRead = append | creat | rdwr;
  return {
    r: rdonly,
    rs: rdonly | sync,
    sr: rdonly | sync,
    "r+": rdwr,
    "rs+": rdwr | sync,
    "sr+": rdwr | sync,
    w: write,
    wx: write | excl,
    xw: write | excl,
    "w+": writeRead,
    "wx+": writeRead | excl,
    "xw+": writeRead | excl,
    a: add,
    ax: add | excl,
    xa: add | excl,
    as: add | sync,
    sa: add | sync,
    "a+": addRead,
    "ax+": addRead | excl,
    "xa+": addRead | excl,
    "as+": addRead | sync,
    "sa+": addRead | sync,
  };
})();

/** Resolve `open(2)` flag bits from a Node flag string or integer. */
export function flagsOf(flags: unknown, fallback: string): number {
  flags ??= fallback;
  if (typeof flags === "number") {
    validateInteger(flags, "flags", -2_147_483_648, 2_147_483_647);
    return flags + 0;
  }
  const bits = typeof flags === "string" ? FLAGS[flags] : undefined;
  if (bits === undefined) throw invalidArgValue("flags", flags);
  return bits;
}

/** Resolve file permission bits from an integer or octal string. */
export function modeOf(mode: unknown, fallback?: number, name = "mode"): number {
  mode ??= fallback;
  if (typeof mode === "string") {
    if (!/^[0-7]+$/.test(mode)) {
      throw invalidArgValue(name, mode, "must be a 32-bit unsigned integer or an octal string");
    }
    return Number.parseInt(mode, 8);
  }
  validateInteger(mode, name, 0, 4_294_967_295);
  return mode;
}

/** Resolve 0..7 mode bits for `access` and `copyFile`. */
export function bitsOf(mode: unknown): number {
  if (mode === undefined || mode === null) return 0;
  validateInteger(mode, "mode", 0, 7);
  return mode;
}

/** Assert that `value` is a boolean. */
export function validateBoolean(value: unknown, name: string): asserts value is boolean {
  if (typeof value !== "boolean") throw invalidArgType(name, "of type boolean", value);
}

/** Normalize an options object or encoding string and validate `encoding`. */
export function optionsOf<T extends object>(options: unknown): T {
  if (options === undefined || options === null || typeof options === "function") return {} as T;
  if (typeof options === "string") options = { encoding: options };
  else if (typeof options !== "object") throw invalidArgType("options", "one of type string or object", options);
  const encoding = (options as { encoding?: unknown }).encoding;
  if (encoding && encoding !== "buffer" && !Buffer.isEncoding(encoding)) {
    throw invalidArgValue("encoding", encoding, "is invalid encoding");
  }
  return options as T;
}

/** Decode `bytes` to a `Buffer` or a string in `encoding`. */
export function decoded(bytes: Uint8Array, encoding: BufferEncoding | null | undefined): string | Buffer {
  const buffer = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return encoding ? buffer.toString(encoding) : buffer;
}

/** Encode a system path string according to `encoding`. */
export function encoded(text: string, encoding: unknown): string | Buffer {
  if (encoding === "buffer") return Buffer.from(text);
  return encoding ? Buffer.from(text).toString(encoding as BufferEncoding) : text;
}

/** Convert a string or `ArrayBufferView` to a `Uint8Array`. */
export function bytesOf(data: unknown, encoding?: BufferEncoding | null): Uint8Array {
  if (typeof data === "string") return Buffer.from(data, encoding ?? "utf8");
  if (data instanceof Uint8Array) return data;
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  throw invalidArgType("data", "of type string or an instance of Buffer, TypedArray, or DataView", data);
}

export interface WriteFileSettings {
  bytes: Uint8Array;
  flags: number;
  mode: number;
  flush: boolean;
}

/** Parse and validate `writeFile` / `appendFile` arguments. */
export function writeFileOptionsOf(data: unknown, options: unknown, fallback: string): WriteFileSettings {
  const settings = optionsOf<{ encoding?: BufferEncoding | null; flag?: unknown; mode?: unknown; flush?: unknown }>(
    options,
  );
  const flush = settings.flush ?? false;
  validateBoolean(flush, "options.flush");
  return {
    bytes: bytesOf(data, settings.encoding),
    flags: flagsOf(settings.flag, fallback),
    mode: modeOf(settings.mode, 0o666),
    flush,
  };
}

/** File metadata matching Node's `fs.Stats`. */
export class Stats {
  declare dev: number;
  declare mode: number;
  declare nlink: number;
  declare uid: number;
  declare gid: number;
  declare rdev: number;
  declare blksize: number;
  declare ino: number;
  declare size: number;
  declare blocks: number;
  declare atimeMs: number;
  declare mtimeMs: number;
  declare ctimeMs: number;
  declare birthtimeMs: number;
  declare atime: Date;
  declare mtime: Date;
  declare ctime: Date;
  declare birthtime: Date;
  declare isFile: () => boolean;
  declare isDirectory: () => boolean;
  declare isSymbolicLink: () => boolean;
  declare isFIFO: () => boolean;
  declare isSocket: () => boolean;
  declare isCharacterDevice: () => boolean;
  declare isBlockDevice: () => boolean;

  constructor(facts: StatsFields);
  constructor(facts: native.Facts);
  constructor(fields: StatsFields | native.Facts) {
    const facts = fields as native.Facts;
    this.dev = facts[0];
    this.mode = facts[1];
    this.nlink = facts[2];
    this.uid = facts[3];
    this.gid = facts[4];
    this.rdev = facts[5];
    this.blksize = facts[6];
    this.ino = facts[7];
    this.size = facts[8];
    this.blocks = facts[9];
    this.atimeMs = facts[10];
    this.mtimeMs = facts[11];
    this.ctimeMs = facts[12];
    this.birthtimeMs = facts[13];
  }
}

for (const name of ["atime", "mtime", "ctime", "birthtime"] as const) {
  const define = (stats: Stats, value: Date) =>
    Object.defineProperty(stats, name, { value, writable: true, enumerable: true, configurable: true });
  Object.defineProperty(Stats.prototype, name, {
    get(this: Stats) {
      define(this, new Date(this[`${name}Ms`]));
      return this[name];
    },
    set(this: Stats, value: Date) {
      define(this, value);
    },
    configurable: true,
  });
}

/** Validate `stat` / `lstat` options. */
export function statOptionsOf(options: unknown): { throwIfNoEntry: boolean } {
  const settings = (options ?? {}) as { bigint?: unknown; throwIfNoEntry?: unknown };
  if (settings.bigint === true) throw invalidArgValue("options.bigint", true, "is not supported");
  return { throwIfNoEntry: settings.throwIfNoEntry !== false };
}

const kind = Symbol("type");

/** Directory entry matching Node's `fs.Dirent`. */
export class Dirent<Name extends string | Buffer = string> {
  declare name: Name;
  declare parentPath: string;
  declare [kind]: number;
  declare isFile: () => boolean;
  declare isDirectory: () => boolean;
  declare isSymbolicLink: () => boolean;
  declare isFIFO: () => boolean;
  declare isSocket: () => boolean;
  declare isCharacterDevice: () => boolean;
  declare isBlockDevice: () => boolean;

  constructor(name: Name, type: number, parentPath: string) {
    this.name = name;
    this.parentPath = parentPath;
    this[kind] = type;
  }
}

for (const [method, modeBit, direntType] of [
  ["isFile", constants.S_IFREG, constants.UV_DIRENT_FILE],
  ["isDirectory", constants.S_IFDIR, constants.UV_DIRENT_DIR],
  ["isSymbolicLink", constants.S_IFLNK, constants.UV_DIRENT_LINK],
  ["isFIFO", constants.S_IFIFO, constants.UV_DIRENT_FIFO],
  ["isSocket", constants.S_IFSOCK, constants.UV_DIRENT_SOCKET],
  ["isCharacterDevice", constants.S_IFCHR, constants.UV_DIRENT_CHAR],
  ["isBlockDevice", constants.S_IFBLK, constants.UV_DIRENT_BLOCK],
] as const) {
  Object.defineProperty(Stats.prototype, method, {
    value: {
      [method](this: Stats) {
        return (this.mode & S_IFMT) === modeBit;
      },
    }[method],
    writable: true,
    configurable: true,
  });
  Object.defineProperty(Dirent.prototype, method, {
    value: {
      [method](this: Dirent) {
        return this[kind] === direntType;
      },
    }[method],
    writable: true,
    configurable: true,
  });
}

export interface ReaddirOptions {
  encoding?: BufferEncoding | "buffer" | null;
  withFileTypes?: boolean;
  recursive?: boolean;
}

/** Validate `readdir` options. */
export function readdirOptionsOf(options: unknown): ReaddirOptions {
  const settings = optionsOf<ReaddirOptions>(options);
  if (settings.recursive !== undefined && settings.recursive !== null) {
    validateBoolean(settings.recursive, "options.recursive");
  }
  return settings;
}

/** Convert flat native `readdir` triples into names, buffers, or `Dirent`s. */
export function readdirResult(path: string, settings: ReaddirOptions, entries: readonly string[]): ReaddirEntry[] {
  const result: ReaddirEntry[] = [];
  for (let index = 0; index < entries.length; index += 3) {
    const parentPath = entries[index] ?? "";
    const name = entries[index + 1] ?? "";
    const type = Number(entries[index + 2] ?? 0);
    if (settings.withFileTypes) {
      result.push(new Dirent(encoded(name, settings.encoding), type, parentPath));
    } else {
      const below = parentPath.slice(path.length).replace(/^\/+/, "");
      result.push(encoded(below === "" ? name : `${below}/${name}`, settings.encoding));
    }
  }
  return result;
}

export interface RmOptions {
  force?: boolean;
  recursive?: boolean;
}

/** Validate `rm` options. */
export function rmOptionsOf(options: unknown): { recursive: boolean; force: boolean } {
  if (options === undefined) return { recursive: false, force: false };
  validateObject(options, "options");
  const settings = { recursive: false, force: false, retryDelay: 100, maxRetries: 0, ...options };
  validateBoolean(settings.force, "options.force");
  validateBoolean(settings.recursive, "options.recursive");
  validateInteger(settings.retryDelay, "options.retryDelay", 0, 2_147_483_647);
  validateInteger(settings.maxRetries, "options.maxRetries", 0, 4_294_967_295);
  return settings;
}

/** Validate `rmdir` options. */
export function validateRmdirOptions(options: unknown): void {
  if ((options as { recursive?: unknown } | undefined)?.recursive !== undefined) {
    throw invalidArgValue("options.recursive", (options as { recursive: unknown }).recursive, "is no longer supported");
  }
  if (options !== undefined) validateObject(options, "options");
}

export interface MkdirOptions {
  recursive?: boolean;
  mode?: Mode;
}

/** Validate `mkdir` options or permission mode. */
export function mkdirOptionsOf(options: unknown): { recursive: boolean; mode: number } {
  const settings = (
    typeof options === "number" || typeof options === "string" ? { mode: options } : (options ?? {})
  ) as MkdirOptions;
  const recursive = settings.recursive ?? false;
  validateBoolean(recursive, "options.recursive");
  return { recursive, mode: modeOf(settings.mode, 0o777, "options.mode") };
}

/** Validate the `type` argument of `symlink`. */
export function validateSymlinkType(type: unknown): void {
  if (type !== undefined && type !== null && type !== "dir" && type !== "file" && type !== "junction") {
    throw invalidArgValue("type", type, "must be one of: 'dir', 'file', 'junction', null, undefined");
  }
}

/** Validate the length argument of `truncate` / `ftruncate`. */
export function lengthOf(length: unknown = 0): number {
  validateInteger(length, "len");
  return Math.max(0, length);
}

/** Validate a `uid` or `gid` argument of `chown`. */
export function ownerOf(id: unknown, name: string): number {
  validateInteger(id, name, -1, 4_294_967_295);
  return id;
}

/** Convert a `utimes` timestamp argument to epoch seconds. */
export function secondsOf(time: unknown, name = "time"): number {
  if (typeof time === "string" && time.trim() !== "" && Number.isFinite(Number(time))) return Number(time);
  if (typeof time === "number" && Number.isFinite(time)) return time < 0 ? Date.now() / 1000 : time;
  if (time instanceof Date) return time.getTime() / 1000;
  throw invalidArgType(name, "an instance of Date or an Time in seconds", time);
}

/** Validate the file position of `read` / `write`. */
export function positionOf(position: unknown, length: number): number | null {
  if (position === undefined || position === null) return null;
  if (typeof position === "bigint") {
    const max = 2n ** 63n - 1n - BigInt(length);
    if (position < -1n || position > max) throw outOfRange("position", `>= -1 && <= ${max}`, position);
    return position < 0n ? null : Number(position);
  }
  if (typeof position !== "number") throw invalidArgType("position", "of type bigint or integer", position);
  validateInteger(position, "position", -1);
  return position < 0 ? null : position;
}

export interface ReadPlan {
  buffer: ArrayBufferView;
  offset: number;
  length: number;
  position: number | null;
}

/** Parse and validate `read` / `readSync` arguments after the file descriptor. */
export function readPlanOf(args: unknown[]): ReadPlan {
  let buffer = args[0];
  let settings: { buffer?: unknown; offset?: unknown; length?: unknown; position?: unknown } = {
    offset: args[1],
    length: args[2],
    position: args[3],
  };
  const named = args.length <= 2 || typeof args[1] === "object";
  if (named) {
    let given = args[1];
    if (args.length <= 1 && !ArrayBuffer.isView(buffer)) [buffer, given] = [undefined, buffer];
    if (given !== undefined && given !== null) validateObject(given, "options");
    settings = given ?? {};
    buffer ??= settings.buffer ?? Buffer.alloc(16_384);
  }
  if (!ArrayBuffer.isView(buffer)) {
    throw invalidArgType("buffer", "an instance of Buffer, TypedArray, or DataView", buffer);
  }
  const offset = settings.offset ?? 0;
  validateInteger(offset, "offset", 0);
  const length = ((named ? (settings.length ?? buffer.byteLength - offset) : settings.length) as number) | 0;
  const position = positionOf(settings.position, length);
  if (length !== 0) {
    if (buffer.byteLength === 0) throw invalidArgValue("buffer", buffer, "is empty and cannot be written");
    if (length < 0) throw outOfRange("length", ">= 0", length);
    if (offset + length > buffer.byteLength) throw outOfRange("length", `<= ${buffer.byteLength - offset}`, length);
  }
  return { buffer, offset, length, position };
}

export interface WritePlan {
  bytes: Uint8Array;
  position: number | null;
}

/** Parse and validate `write` / `writeSync` arguments after the file descriptor. */
export function writePlanOf(args: unknown[]): WritePlan {
  const [data, first, second, third] = args;
  if (typeof data === "string") {
    const encoding = Buffer.isEncoding(second) ? second : "utf8";
    if (encoding === "hex" && data.length % 2 !== 0) {
      throw invalidArgValue("encoding", second, `is invalid for data of length ${data.length}`);
    }
    return { bytes: Buffer.from(data, encoding), position: typeof first === "number" && first >= 0 ? first : null };
  }
  if (!ArrayBuffer.isView(data)) {
    throw invalidArgType("buffer", "of type string or an instance of Buffer, TypedArray, or DataView", data);
  }
  const settings = (
    typeof first === "object" && first !== null ? first : { offset: first, length: second, position: third }
  ) as { offset?: unknown; length?: unknown; position?: unknown };
  const offset = settings.offset ?? 0;
  validateInteger(offset, "offset", 0);
  const length = typeof settings.length === "number" ? settings.length : data.byteLength - offset;
  if (offset > data.byteLength) throw outOfRange("offset", `<= ${data.byteLength}`, offset);
  if (length > data.byteLength - offset) throw outOfRange("length", `<= ${data.byteLength - offset}`, length);
  if (length < 0) throw outOfRange("length", ">= 0", length);
  validateInteger(length, "length", 0, 2_147_483_647);
  const position = typeof settings.position === "number" && settings.position >= 0 ? settings.position : null;
  return { bytes: new Uint8Array(data.buffer, data.byteOffset + offset, length), position };
}

export interface WrappedFailure {
  readonly code: string;
  readonly errno: number;
  readonly description: string;
  readonly syscall: string;
  readonly path: string;
}

export interface ErrnoError extends Error {
  errno: number;
  code: string;
  syscall: string;
  path?: string;
  dest?: string;
  info?: { message: string; path?: string; syscall: string; errno: number; code: string };
}

class SystemError extends Error {}
Object.defineProperty(SystemError.prototype, "name", { value: "SystemError", writable: true, configurable: true });

/** Build a Node `SystemError` wrapping a syscall failure. */
export function wrappedError(code: string, text: string, failure: WrappedFailure): ErrnoError {
  const error = new SystemError(
    `${text}: ${failure.syscall} returned ${failure.code} (${failure.description}) ${failure.path}`,
  ) as ErrnoError;
  error.code = code;
  error.info = {
    message: failure.description,
    path: failure.path,
    syscall: failure.syscall,
    errno: -failure.errno,
    code: failure.code,
  };
  error.errno = -failure.errno;
  error.syscall = failure.syscall;
  error.path = failure.path;
  Error.captureStackTrace(error, wrappedError);
  return error;
}

/** Convert an `EISDIR` error from `rm` into Node's `ERR_FS_EISDIR`. */
export function rmError(failure: unknown): unknown {
  const error = failure as ErrnoError;
  if (error.code !== "EISDIR" || error.syscall !== "rm" || error.path === undefined) return failure;
  return wrappedError("ERR_FS_EISDIR", "Path is a directory", {
    ...error,
    description: "is a directory",
    path: error.path,
  });
}
