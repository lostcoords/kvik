/**
 * The shared code of `node:fs` and `node:fs/promises`: the checks of the arguments, the flags, `Stats`, `Dirent`, and
 * the forms of the arguments of `read` and `write`. Each check throws the error of Node for a bad argument.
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

/** A path as Node takes it: a string, the bytes of a path, or a `file:` URL. */
export type PathLike = string | Uint8Array | URL;

/** The flags of a call that opens a file, as a string such as `"r"`, or the bits of `open(2)`. */
export type OpenMode = string | number;

/** The permissions of a file, as a number or an octal string. */
export type Mode = number | string;

/** The bits of the mode that give the kind of a file. */
const S_IFMT = 0o17_0000;

/** The constants of the system: the flags of `open(2)`, the bits of `access(2)`, and the kinds of a file. */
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

/**
 * The path of `value`, as the system takes it.
 *
 * @param value A string, the bytes of a path, or a `file:` URL.
 * @param name The name of the argument in an error.
 * @returns The path.
 */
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

/**
 * The number of the file descriptor `value`.
 *
 * @param value The descriptor.
 * @returns The descriptor.
 */
export function fdOf(value: unknown): number {
  validateInteger(value, "fd", 0, 2_147_483_647);
  return value + 0;
}

/**
 * `value` names a file descriptor, as `readFile` and `writeFile` take one: a 32-bit integer.
 *
 * @param value The path or the descriptor.
 * @returns Whether it is a descriptor.
 */
export function isFd(value: unknown): value is number {
  return typeof value === "number" && (value | 0) === value;
}

/** The bits of `open(2)` of the flag strings of Node. */
const FLAGS: Readonly<Record<string, number>> = (() => {
  const {
    O_RDONLY = 0,
    O_RDWR = 0,
    O_WRONLY = 0,
    O_CREAT = 0,
    O_EXCL = 0,
    O_TRUNC = 0,
    O_APPEND = 0,
    O_SYNC = 0,
  } = native.constants();
  const write = O_TRUNC | O_CREAT | O_WRONLY;
  const append = O_APPEND | O_CREAT | O_WRONLY;
  return {
    r: O_RDONLY,
    rs: O_RDONLY | O_SYNC,
    sr: O_RDONLY | O_SYNC,
    "r+": O_RDWR,
    "rs+": O_RDWR | O_SYNC,
    "sr+": O_RDWR | O_SYNC,
    w: write,
    wx: write | O_EXCL,
    xw: write | O_EXCL,
    "w+": O_TRUNC | O_CREAT | O_RDWR,
    "wx+": O_TRUNC | O_CREAT | O_RDWR | O_EXCL,
    "xw+": O_TRUNC | O_CREAT | O_RDWR | O_EXCL,
    a: append,
    ax: append | O_EXCL,
    xa: append | O_EXCL,
    as: append | O_SYNC,
    sa: append | O_SYNC,
    "a+": O_APPEND | O_CREAT | O_RDWR,
    "ax+": O_APPEND | O_CREAT | O_RDWR | O_EXCL,
    "xa+": O_APPEND | O_CREAT | O_RDWR | O_EXCL,
    "as+": O_APPEND | O_CREAT | O_RDWR | O_SYNC,
    "sa+": O_APPEND | O_CREAT | O_RDWR | O_SYNC,
  };
})();

/**
 * The bits of `open(2)` of `flags`.
 *
 * @param flags A flag string of Node, such as `"a+"`, or the bits.
 * @param fallback The flags when `flags` is missing.
 * @returns The bits.
 */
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

/**
 * The permissions of `mode`.
 *
 * @param mode A number, an octal string, or `undefined` for `fallback`.
 * @param fallback The permissions when `mode` is missing. Without it, a missing `mode` is an error.
 * @param name The name of the argument in an error.
 * @returns The permissions.
 */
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

/**
 * The mode of `access` and `copyFile`: the bits 0 to 7, `0` by default.
 *
 * @param mode The mode.
 * @returns The bits.
 */
export function bitsOf(mode: unknown): number {
  if (mode === undefined || mode === null) return 0;
  validateInteger(mode, "mode", 0, 7);
  return mode;
}

/**
 * Check that `value`, the option `name`, is a boolean.
 *
 * @param value The value.
 * @param name The name of the option, such as `options.recursive`.
 */
export function validateBoolean(value: unknown, name: string): asserts value is boolean {
  if (typeof value !== "boolean") throw invalidArgType(name, "of type boolean", value);
}

/**
 * The options of a call as an object: a string is the encoding, and a function or nothing is no option.
 *
 * @param options The options, an encoding, or nothing.
 * @returns The options.
 */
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

/**
 * `bytes` as a `Buffer`, or as text in `encoding`.
 *
 * @param bytes The bytes.
 * @param encoding The encoding, or `undefined` or `null` for a `Buffer`.
 * @returns The value.
 */
export function decoded(bytes: Uint8Array, encoding: BufferEncoding | null | undefined): string | Buffer {
  const buffer = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return encoding ? buffer.toString(encoding) : buffer;
}

/**
 * `text`, a name that the system gave, as the value of the `encoding` option of `readdir`, `readlink`, `realpath`, and
 * `mkdtemp`: a `Buffer` for `"buffer"`, text in the encoding, or `text`.
 *
 * @param text The name.
 * @param encoding The encoding.
 * @returns The value.
 */
export function encoded(text: string, encoding: unknown): string | Buffer {
  if (encoding === "buffer") return Buffer.from(text);
  return encoding ? Buffer.from(text).toString(encoding as BufferEncoding) : text;
}

/** The data of a write: a string or the bytes of a view. */
export type WriteData = string | ArrayBufferView;

/**
 * The bytes of `data`.
 *
 * @param data A string in `encoding`, or a view of bytes.
 * @param encoding The encoding of a string. The default is `utf8`.
 * @returns The bytes.
 */
export function bytesOf(data: unknown, encoding?: BufferEncoding | null): Uint8Array {
  if (typeof data === "string") return Buffer.from(data, encoding ?? "utf8");
  if (data instanceof Uint8Array) return data;
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  throw invalidArgType("data", "of type string or an instance of Buffer, TypedArray, or DataView", data);
}

/** The options of `writeFile` and `appendFile`, and what `write` does with them. */
export interface WriteFileSettings {
  bytes: Uint8Array;
  flags: number;
  mode: number;
  flush: boolean;
}

/**
 * The arguments of `writeFile` and `appendFile`.
 *
 * @param data The data.
 * @param options The options.
 * @param fallback The flags when the options give none.
 * @returns The bytes, the flags, the permissions, and whether to flush.
 */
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

/** The facts of a path, as Node gives them. Each time has its milliseconds and its `Date`. */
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

  /** The fields of `facts`, in the order of the native values. The `StatsFields` form gives the type of Node. */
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

  isFile(): boolean {
    return (this.mode & S_IFMT) === constants.S_IFREG;
  }

  isDirectory(): boolean {
    return (this.mode & S_IFMT) === constants.S_IFDIR;
  }

  isSymbolicLink(): boolean {
    return (this.mode & S_IFMT) === constants.S_IFLNK;
  }

  isFIFO(): boolean {
    return (this.mode & S_IFMT) === constants.S_IFIFO;
  }

  isSocket(): boolean {
    return (this.mode & S_IFMT) === constants.S_IFSOCK;
  }

  isCharacterDevice(): boolean {
    return (this.mode & S_IFMT) === constants.S_IFCHR;
  }

  isBlockDevice(): boolean {
    return (this.mode & S_IFMT) === constants.S_IFBLK;
  }
}

/** Each time of `Stats`: the first read makes the `Date` of its milliseconds, and an assignment replaces it. */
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

/**
 * The options of `stat` and `lstat`.
 *
 * @param options The options.
 * @returns The options, with `throwIfNoEntry` for a path that is missing.
 */
export function statOptionsOf(options: unknown): { throwIfNoEntry: boolean } {
  const settings = (options ?? {}) as { bigint?: unknown; throwIfNoEntry?: unknown };
  if (settings.bigint === true) throw invalidArgValue("options.bigint", true, "is not supported");
  return { throwIfNoEntry: settings.throwIfNoEntry !== false };
}

/** The kind of a `Dirent`, a `UV_DIRENT_*` number. */
const kind = Symbol("type");

/** An entry of a directory, as Node gives it. */
export class Dirent<Name extends string | Buffer = string> {
  /** The name of the entry. */
  declare name: Name;
  /** The directory of the entry. */
  declare parentPath: string;
  declare [kind]: number;

  /** The entry `name` in `parentPath`, of the `UV_DIRENT_*` kind `type`. */
  constructor(name: Name, type: number, parentPath: string) {
    this.name = name;
    this.parentPath = parentPath;
    this[kind] = type;
  }

  isFile(): boolean {
    return this[kind] === constants.UV_DIRENT_FILE;
  }

  isDirectory(): boolean {
    return this[kind] === constants.UV_DIRENT_DIR;
  }

  isSymbolicLink(): boolean {
    return this[kind] === constants.UV_DIRENT_LINK;
  }

  isFIFO(): boolean {
    return this[kind] === constants.UV_DIRENT_FIFO;
  }

  isSocket(): boolean {
    return this[kind] === constants.UV_DIRENT_SOCKET;
  }

  isCharacterDevice(): boolean {
    return this[kind] === constants.UV_DIRENT_CHAR;
  }

  isBlockDevice(): boolean {
    return this[kind] === constants.UV_DIRENT_BLOCK;
  }
}

/** The options of `readdir`. */
export interface ReaddirOptions {
  encoding?: BufferEncoding | "buffer" | null;
  withFileTypes?: boolean;
  recursive?: boolean;
}

/** An entry of `readdir`: a name, its bytes, or a `Dirent`. */
export type ReaddirEntry = string | Buffer | Dirent<string | Buffer>;

/**
 * The options of `readdir`.
 *
 * @param options The options, or an encoding.
 * @returns The options.
 */
export function readdirOptionsOf(options: unknown): ReaddirOptions {
  const settings = optionsOf<ReaddirOptions>(options);
  if (settings.recursive !== undefined && settings.recursive !== null) {
    validateBoolean(settings.recursive, "options.recursive");
  }
  return settings;
}

/**
 * The entries of `readdir` from the entries of the native.
 *
 * @param path The path of the directory.
 * @param settings The options.
 * @param entries The entries of the native, with the directories below when `recursive`.
 * @returns The names, the bytes of the names, or the `Dirent`s.
 */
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

/** The options of `rm`. */
export interface RmOptions {
  force?: boolean;
  recursive?: boolean;
}

/**
 * The options of `rm`.
 *
 * @param options The options.
 * @returns Whether to remove a directory, and whether a missing path is no failure.
 */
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

/**
 * Check the options of `rmdir`, which has none that it supports.
 *
 * @param options The options.
 */
export function validateRmdirOptions(options: unknown): void {
  if ((options as { recursive?: unknown } | undefined)?.recursive !== undefined) {
    throw invalidArgValue("options.recursive", (options as { recursive: unknown }).recursive, "is no longer supported");
  }
  if (options !== undefined) validateObject(options, "options");
}

/** The options of `mkdir`. */
export interface MkdirOptions {
  recursive?: boolean;
  mode?: Mode;
}

/**
 * The options of `mkdir`: a number or a string is the permissions.
 *
 * @param options The options, or the permissions.
 * @returns Whether to create the parents, and the permissions.
 */
export function mkdirOptionsOf(options: unknown): { recursive: boolean; mode: number } {
  const settings = (
    typeof options === "number" || typeof options === "string" ? { mode: options } : (options ?? {})
  ) as MkdirOptions;
  const recursive = settings.recursive === undefined ? false : settings.recursive;
  validateBoolean(recursive, "options.recursive");
  return { recursive, mode: modeOf(settings.mode, 0o777, "options.mode") };
}

/**
 * The type of a symbolic link: it names the kind of the target on Windows, and makes no difference here.
 *
 * @param type The type.
 */
export function validateSymlinkType(type: unknown): void {
  if (type !== undefined && type !== null && type !== "dir" && type !== "file" && type !== "junction") {
    throw invalidArgValue("type", type, "must be one of: 'dir', 'file', 'junction', null, undefined");
  }
}

/**
 * The length of `truncate` and `ftruncate`: a negative length is 0.
 *
 * @param length The length.
 * @returns The length.
 */
export function lengthOf(length: unknown = 0): number {
  validateInteger(length, "len");
  return Math.max(0, length);
}

/**
 * The id of a user or a group of `chown`: `-1` leaves it as it is.
 *
 * @param id The id.
 * @param name `uid` or `gid`.
 * @returns The id.
 */
export function ownerOf(id: unknown, name: string): number {
  validateInteger(id, name, -1, 4_294_967_295);
  return id;
}

/**
 * The seconds of a time of `utimes`: a number of seconds, a numeric string, or a `Date`. A negative number is now.
 *
 * @param time The time.
 * @param name The name of the argument.
 * @returns The seconds since the epoch.
 */
export function secondsOf(time: unknown, name = "time"): number {
  if (typeof time === "string" && time.trim() !== "" && Number.isFinite(Number(time))) return Number(time);
  if (typeof time === "number" && Number.isFinite(time)) return time < 0 ? Date.now() / 1000 : time;
  if (time instanceof Date) return time.getTime() / 1000;
  throw invalidArgType(name, "an instance of Date or an Time in seconds", time);
}

/**
 * The position of a read or a write: `null` for the current position.
 *
 * @param position The position, a number or a bigint, or `undefined` or `null`.
 * @param length The count of bytes that the call moves.
 * @returns The position.
 */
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

/** What a `read` does: into `buffer` from `offset`, at most `length` bytes, at `position`. */
export interface ReadPlan {
  buffer: ArrayBufferView;
  offset: number;
  length: number;
  position: number | null;
}

/**
 * The arguments of `read` and `readSync` after the file descriptor, in each form of Node: `(buffer, offset, length,
 * position)`, `(buffer, options)`, `(buffer)`, and for `read` also `(options)` and nothing, which read into a new buffer
 * of 16 KiB. The checks run before the read, so no call asks for more bytes than the buffer holds.
 *
 * @param args The arguments, without the callback.
 * @returns The plan of the read.
 */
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

/** What a `write` does: the bytes to write, at `position`. */
export interface WritePlan {
  bytes: Uint8Array;
  position: number | null;
}

/**
 * The arguments of `write` and `writeSync` after the file descriptor, in each form of Node: `(buffer, offset, length,
 * position)`, `(buffer, options)`, and `(string, position, encoding)`.
 *
 * @param args The data, then its arguments, without the callback.
 * @returns The plan of the write.
 */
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

/** The failure of the system that a wrapper error of Node names. */
export interface WrappedFailure {
  readonly code: string;
  /** The negative error number, as libuv gives it. */
  readonly errno: number;
  readonly description: string;
  readonly syscall: string;
  readonly path: string;
}

/** An error of the operating system, as Node gives it. */
export interface ErrnoError extends Error {
  errno: number;
  code: string;
  syscall: string;
  path?: string;
  dest?: string;
  /** The failure that a wrapper error of Node names, such as `ERR_FS_EISDIR`. */
  info?: { message: string; path?: string; syscall: string; errno: number; code: string };
}

/** The class of an error of Node that wraps a failure of the system. */
class SystemError extends Error {}
Object.defineProperty(SystemError.prototype, "name", { value: "SystemError", writable: true, configurable: true });

/**
 * The error of Node that wraps `failure`, such as `ERR_FS_EISDIR`: a `SystemError` with the code `code`, the `info` of
 * the failure, and the message `Path is a directory: rm returned EISDIR (is a directory) a`, with the positive `errno`.
 *
 * @param code The code of the error, such as `ERR_FS_EISDIR`.
 * @param text The start of the message, such as `Path is a directory`.
 * @param failure The failure of the system.
 * @returns The error.
 */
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

/**
 * What `rm` threw: an `EISDIR` becomes the `ERR_FS_EISDIR` of Node, and any other error stays.
 *
 * @param failure The throw of `rm`.
 * @returns The error.
 */
export function rmError(failure: unknown): unknown {
  const error = failure as ErrnoError;
  if (error.code !== "EISDIR" || error.syscall !== "rm" || error.path === undefined) return failure;
  return wrappedError("ERR_FS_EISDIR", "Path is a directory", {
    ...error,
    description: "is a directory",
    path: error.path,
  });
}
