/**
 * The shared code of `node:fs` and `node:fs/promises`: the checks of the arguments, the flags, `Stats`, `Dirent`, and
 * the operations that give a promise. Each operation of this module checks its arguments with a throw, and gives a
 * promise of its work; `node:fs/promises` turns the throw into a rejection.
 */

import type { CodedError } from "kvik:internal/errors";
import { invalidArgType, invalidArgValue, outOfRange, systemAsync } from "kvik:internal/errors";
import * as native from "kvik:internal/fs/native";
import type { BufferEncoding } from "node:buffer";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";

/** A path as Node takes it: a string, the bytes of a path, or a `file:` URL. */
export type PathLike = string | Uint8Array | URL;

/** The flags of a call that opens a file, as a string such as `"r"`, or the bits of `open(2)`. */
export type OpenMode = string | number;

/** The permissions of a file, as a number or an octal string. */
export type Mode = number | string;

/** The constants of the system: the flags of `open(2)`, the bits of `access(2)`, and the kinds of a file. */
export const constants: Readonly<Record<string, number>> = Object.freeze({
  ...native.constants(),
  S_IFMT: 0o17_0000,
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

/** The value of the constant `name`. */
function constant(name: string): number {
  return constants[name] ?? 0;
}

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
  else if (value instanceof URL && value.protocol === "file:") path = fileURLToPath(value);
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
  if (typeof value !== "number") throw invalidArgType("fd", "of type number", value);
  if (!Number.isInteger(value) || value < 0 || value > 2_147_483_647) {
    throw outOfRange("fd", Number.isInteger(value) ? ">= 0 && <= 2147483647" : "an integer", value);
  }
  return value;
}

/** The bits of `open(2)` of each flag string of Node. */
const FLAGS: Readonly<Record<string, readonly string[]>> = {
  r: ["O_RDONLY"],
  rs: ["O_RDONLY", "O_SYNC"],
  sr: ["O_RDONLY", "O_SYNC"],
  "r+": ["O_RDWR"],
  "rs+": ["O_RDWR", "O_SYNC"],
  "sr+": ["O_RDWR", "O_SYNC"],
  w: ["O_TRUNC", "O_CREAT", "O_WRONLY"],
  wx: ["O_TRUNC", "O_CREAT", "O_WRONLY", "O_EXCL"],
  xw: ["O_TRUNC", "O_CREAT", "O_WRONLY", "O_EXCL"],
  "w+": ["O_TRUNC", "O_CREAT", "O_RDWR"],
  "wx+": ["O_TRUNC", "O_CREAT", "O_RDWR", "O_EXCL"],
  "xw+": ["O_TRUNC", "O_CREAT", "O_RDWR", "O_EXCL"],
  a: ["O_APPEND", "O_CREAT", "O_WRONLY"],
  ax: ["O_APPEND", "O_CREAT", "O_WRONLY", "O_EXCL"],
  xa: ["O_APPEND", "O_CREAT", "O_WRONLY", "O_EXCL"],
  as: ["O_APPEND", "O_CREAT", "O_WRONLY", "O_SYNC"],
  sa: ["O_APPEND", "O_CREAT", "O_WRONLY", "O_SYNC"],
  "a+": ["O_APPEND", "O_CREAT", "O_RDWR"],
  "ax+": ["O_APPEND", "O_CREAT", "O_RDWR", "O_EXCL"],
  "xa+": ["O_APPEND", "O_CREAT", "O_RDWR", "O_EXCL"],
  "as+": ["O_APPEND", "O_CREAT", "O_RDWR", "O_SYNC"],
  "sa+": ["O_APPEND", "O_CREAT", "O_RDWR", "O_SYNC"],
};

/**
 * The bits of `open(2)` of `flags`.
 *
 * @param flags A flag string of Node, such as `"a+"`, or the bits.
 * @param fallback The flags when `flags` is missing.
 * @returns The bits.
 */
export function flagsOf(flags: unknown, fallback: string): number {
  if (flags === undefined || flags === null) flags = fallback;
  if (typeof flags === "number") return flags;
  const names = typeof flags === "string" ? FLAGS[flags] : undefined;
  if (names === undefined) throw invalidArgValue("flags", flags);
  return names.reduce((bits, name) => bits | constant(name), 0);
}

/**
 * The permissions of `mode`.
 *
 * @param mode A number, an octal string, or `undefined`.
 * @param fallback The permissions when `mode` is missing.
 * @returns The permissions.
 */
export function modeOf(mode: unknown, fallback: number): number {
  if (mode === undefined || mode === null) return fallback;
  if (typeof mode === "string") {
    if (!/^[0-7]+$/.test(mode)) {
      throw invalidArgValue("mode", mode, "must be a 32-bit unsigned integer or an octal string");
    }
    mode = Number.parseInt(mode, 8);
  }
  if (typeof mode !== "number") throw invalidArgType("mode", "of type number", mode);
  if (!Number.isInteger(mode) || mode < 0 || mode > 4_294_967_295) {
    throw outOfRange("mode", ">= 0 && <= 4294967295", mode);
  }
  return mode;
}

/**
 * The options of a call as an object: a string is the encoding.
 *
 * @param options The options, an encoding, or nothing.
 * @returns The options.
 */
export function optionsOf<T extends object>(options: unknown): T {
  if (options === undefined || options === null) return {} as T;
  if (typeof options === "string") return { encoding: options } as unknown as T;
  if (typeof options !== "object") throw invalidArgType("options", "of type object", options);
  return options as T;
}

/**
 * `bytes` as a `Buffer`, or as text in `encoding`.
 *
 * @param bytes The bytes.
 * @param encoding The encoding, or `undefined` or `"buffer"` for a `Buffer`.
 * @returns The value.
 */
export function decoded(bytes: Uint8Array, encoding: BufferEncoding | "buffer" | null | undefined): string | Buffer {
  const buffer = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return encoding === undefined || encoding === null || encoding === "buffer" ? buffer : buffer.toString(encoding);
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

/** The kind of the file of `mode`. */
function kindOf(mode: number): number {
  return mode & constant("S_IFMT");
}

/** The facts of a path, as Node gives them. Each time has its milliseconds and its `Date`. */
export class Stats {
  dev: number;
  mode: number;
  nlink: number;
  uid: number;
  gid: number;
  rdev: number;
  blksize: number;
  ino: number;
  size: number;
  blocks: number;
  atimeMs: number;
  mtimeMs: number;
  ctimeMs: number;
  birthtimeMs: number;

  /** The facts of `facts`, a record of the native. */
  constructor(facts: native.Facts) {
    this.dev = facts.dev;
    this.mode = facts.mode;
    this.nlink = facts.nlink;
    this.uid = facts.uid;
    this.gid = facts.gid;
    this.rdev = facts.rdev;
    this.blksize = facts.blksize;
    this.ino = facts.ino;
    this.size = facts.size;
    this.blocks = facts.blocks;
    this.atimeMs = facts.atimeMs;
    this.mtimeMs = facts.mtimeMs;
    this.ctimeMs = facts.ctimeMs;
    this.birthtimeMs = facts.birthtimeMs;
  }

  get atime(): Date {
    return new Date(this.atimeMs);
  }

  get mtime(): Date {
    return new Date(this.mtimeMs);
  }

  get ctime(): Date {
    return new Date(this.ctimeMs);
  }

  get birthtime(): Date {
    return new Date(this.birthtimeMs);
  }

  isFile(): boolean {
    return kindOf(this.mode) === constant("S_IFREG");
  }

  isDirectory(): boolean {
    return kindOf(this.mode) === constant("S_IFDIR");
  }

  isSymbolicLink(): boolean {
    return kindOf(this.mode) === constant("S_IFLNK");
  }

  isFIFO(): boolean {
    return kindOf(this.mode) === constant("S_IFIFO");
  }

  isSocket(): boolean {
    return kindOf(this.mode) === constant("S_IFSOCK");
  }

  isCharacterDevice(): boolean {
    return kindOf(this.mode) === constant("S_IFCHR");
  }

  isBlockDevice(): boolean {
    return kindOf(this.mode) === constant("S_IFBLK");
  }
}

/** The kind of a `Dirent`, a `UV_DIRENT_*` number. */
const kind = Symbol("type");

/** An entry of a directory, as Node gives it. */
export class Dirent {
  /** The name of the entry, or its path below the directory of a recursive `readdir`. */
  name: string;
  /** The directory of the entry. */
  parentPath: string;
  [kind]: number;

  /** The entry `name` in `parentPath`, of the `UV_DIRENT_*` kind `type`. */
  constructor(name: string, type: number, parentPath: string) {
    this.name = name;
    this.parentPath = parentPath;
    this[kind] = type;
  }

  isFile(): boolean {
    return this[kind] === 1;
  }

  isDirectory(): boolean {
    return this[kind] === 2;
  }

  isSymbolicLink(): boolean {
    return this[kind] === 3;
  }

  isFIFO(): boolean {
    return this[kind] === 4;
  }

  isSocket(): boolean {
    return this[kind] === 5;
  }

  isCharacterDevice(): boolean {
    return this[kind] === 6;
  }

  isBlockDevice(): boolean {
    return this[kind] === 7;
  }
}

/** The options of `readdir`. */
export interface ReaddirOptions {
  encoding?: BufferEncoding | "buffer" | null;
  withFileTypes?: boolean;
  recursive?: boolean;
}

/** An entry of `readdir`: a name, its bytes, or a `Dirent`. */
export type ReaddirEntry = string | Buffer | Dirent;

/** The parts of a path, joined with `/`. */
function joined(folder: string, name: string): string {
  return folder.endsWith("/") ? `${folder}${name}` : `${folder}/${name}`;
}

/**
 * The entries of `readdir` from the entries of each directory that `read` gives. A recursive read goes through each
 * directory in breadth-first order, as Node does.
 */
function* entriesOf(
  path: string,
  options: ReaddirOptions,
  read: (folder: string) => native.Entry[],
): Generator<ReaddirEntry, void> {
  const queue: [string, string][] = [[path, ""]];
  for (let next = queue.shift(); next !== undefined; next = queue.shift()) {
    const folder = next[0];
    const below = next[1];
    for (const entry of read(folder)) {
      const name = below === "" ? entry.name : `${below}/${entry.name}`;
      if (options.recursive === true && entry.kind === 2) queue.push([joined(folder, entry.name), name]);
      if (options.withFileTypes === true) yield new Dirent(entry.name, entry.kind, folder);
      else yield options.encoding === "buffer" ? Buffer.from(name) : name;
    }
  }
}

/**
 * The entries of the directory at `path`.
 *
 * @param path The path.
 * @param options The options.
 * @returns The entries.
 */
export function readdirSync(path: string, options: ReaddirOptions): ReaddirEntry[] {
  return [...entriesOf(path, options, native.readdir)];
}

/**
 * The entries of the directory at `path`, as `readdirSync` gives them.
 *
 * @param path The path.
 * @param options The options.
 * @returns The promise of the entries.
 */
export async function readdirAsync(path: string, options: ReaddirOptions): Promise<ReaddirEntry[]> {
  const read = new Map<string, native.Entry[]>();
  const pending = [path];
  for (let folder = pending.shift(); folder !== undefined; folder = pending.shift()) {
    const entries = await systemAsync(native.readdirAsync(folder));
    read.set(folder, entries);
    if (options.recursive === true) {
      for (const entry of entries) if (entry.kind === 2) pending.push(joined(folder, entry.name));
    }
  }
  return [...entriesOf(path, options, (folder) => read.get(folder) ?? [])];
}

/** The class of an error of Node that wraps a failure of the system, such as `ERR_FS_EISDIR`. */
class SystemError extends Error {}
Object.defineProperty(SystemError.prototype, "name", { value: "SystemError", writable: true, configurable: true });

/**
 * `value` names a file descriptor: an integer in the range of an `int32`, as Node checks it.
 *
 * @param value The path or the descriptor.
 * @returns Whether it is a descriptor.
 */
export function isFd(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= -2_147_483_648 && value <= 2_147_483_647;
}

/**
 * The `SystemError` of Node with the code `ERR_FS_EISDIR`, which `rm` throws for a directory without `recursive`.
 *
 * @param path The path of the directory.
 * @returns The error.
 */
export function directoryError(path: string): CodedError {
  const error = new SystemError(`Path is a directory: rm returned EISDIR (is a directory) ${path}`) as CodedError & {
    info: object;
    errno: number;
    syscall: string;
    path: string;
  };
  error.code = "ERR_FS_EISDIR";
  error.info = { code: "EISDIR", message: "is a directory", path, syscall: "rm", errno: 21 };
  error.errno = 21;
  error.syscall = "rm";
  error.path = path;
  return error;
}

/** The options of `rm`. */
export interface RmOptions {
  force?: boolean;
  recursive?: boolean;
}

/** The options of `cp`. */
export interface CopyOptions {
  /** Replace a file that exists. The default is `true`. */
  force?: boolean;
  /** Fail when a file exists, without `force`. */
  errorOnExist?: boolean;
  /** Copy a directory and its entries. */
  recursive?: boolean;
  /** Keep the times of each file. */
  preserveTimestamps?: boolean;
  /** Copy only the paths that `filter` accepts. */
  filter?: (source: string, destination: string) => boolean | Promise<boolean>;
}

/**
 * The `SystemError` of Node of `cp` with `code` and `message`.
 *
 * @param code The code, such as `ERR_FS_EISDIR`.
 * @param message The text.
 * @returns The error.
 */
export function copyError(code: string, message: string): CodedError {
  const error = new SystemError(message) as CodedError;
  error.code = code;
  return error;
}

/** The access bits of `access`, `F_OK` by default. */
export function accessMode(mode: unknown): number {
  return mode === undefined ? constant("F_OK") : modeOf(mode, 0);
}

/** The seconds of a time of `utimes`: a number of seconds, a numeric string, or a `Date`. */
export function secondsOf(time: unknown, name: string): number {
  if (time instanceof Date) return time.getTime() / 1000;
  if (typeof time === "number") return time;
  if (typeof time === "string" && time.trim() !== "" && Number.isFinite(Number(time))) return Number(time);
  throw invalidArgType(name, "of type number or an instance of Date", time);
}

/** The position of a read or a write: `null` for the current position. */
export function positionOf(position: unknown): number | null {
  if (position === undefined || position === null) return null;
  if (typeof position === "bigint") position = Number(position);
  if (typeof position !== "number") throw invalidArgType("position", "of type number or bigint", position);
  return position < 0 ? null : position;
}
