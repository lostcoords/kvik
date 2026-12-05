/**
 * Files and directories, as `node:fs` gives them: the sync forms, the callback forms, and `promises`.
 * - A path is a string, the bytes of a path, or a `file:` URL. A relative path starts in the working folder.
 * - A failure of the system throws, or rejects with, an `Error` of Node: `ENOENT: no such file or directory, open
 *   'a.txt'`, with `errno`, `code`, `syscall`, `path`, and `dest`.
 * - A bad argument throws a `TypeError` or a `RangeError` with a `code`, such as `ERR_INVALID_ARG_TYPE`. A function of
 *   `node:fs/promises` rejects with it.
 * - A file descriptor is the number of the system, as in Node.
 * - Missing: the streams, `watch`, `glob`, `opendir`, `statfs`, `readv`, `writev`, `lchmod`, `fchown`, `fdatasync`, and
 *   `BigIntStats`: a call of `stat` with `bigint: true` throws.
 */
declare module "node:fs" {
  import type { Buffer, BufferEncoding } from "node:buffer";

  /** A path: a string, the bytes of a path, or a `file:` URL. */
  export type PathLike = string | Uint8Array | URL;
  /** The flags of a call that opens a file, as a string such as `"r"`, or the bits of `open(2)`. */
  export type OpenMode = string | number;
  /** The permissions of a file, as a number or an octal string. */
  export type Mode = number | string;
  /** The data of a write: a string, or the bytes of a view. */
  export type WriteData = string | ArrayBufferView;
  /** A time of `utimes`: seconds since the epoch, a numeric string, or a `Date`. */
  export type TimeLike = number | string | Date;

  /** An error of the system, with the fields of Node. */
  export interface ErrnoException extends Error {
    errno?: number;
    code?: string;
    syscall?: string;
    path?: string;
    dest?: string;
  }

  /** The callback of an operation: the error, or `null` and the values. */
  export type Callback<T extends unknown[] = []> = (error: ErrnoException | null, ...values: T) => void;

  /** The options of `readFile`. */
  export interface ReadFileOptions {
    encoding?: BufferEncoding | null;
    flag?: OpenMode;
  }

  /** The options of `writeFile` and `appendFile`. */
  export interface WriteFileOptions {
    encoding?: BufferEncoding | null;
    /** The permissions of a new file. The default is `0o666`. */
    mode?: Mode;
    flag?: OpenMode;
    /** Force the data to the disk before the call ends. */
    flush?: boolean;
  }

  /** The options of `mkdir`. */
  export interface MkdirOptions {
    /** Also create the missing parents, and accept a directory that exists. */
    recursive?: boolean;
    /** The permissions of a new directory. The default is `0o777`. */
    mode?: Mode;
  }

  /** An entry of `readdir`: a name, the bytes of a name, or a `Dirent`. */
  export type ReaddirEntry = string | Buffer | Dirent<string | Buffer>;

  /** The options of `readdir`. */
  export interface ReaddirOptions {
    encoding?: BufferEncoding | "buffer" | null;
    /** Give a `Dirent` for each entry. */
    withFileTypes?: boolean;
    /** Also give the entries of each directory below, in breadth-first order. */
    recursive?: boolean;
  }

  /** The options of `stat` and `lstat`. */
  export interface StatOptions {
    bigint?: false;
  }

  /** The options of `statSync` and `lstatSync`. */
  export interface StatSyncOptions extends StatOptions {
    /** With `false`, a missing path gives `undefined`. */
    throwIfNoEntry?: boolean;
  }

  /** The options of `rm`. */
  export interface RmOptions {
    /** A missing path is no failure. */
    force?: boolean;
    /** Also remove a directory and its entries. */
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
    /** Copy what a link points to, not the link. */
    dereference?: boolean;
    /** Keep the text of a link, not its absolute path. */
    verbatimSymlinks?: boolean;
    /** The mode of the copy of a file: `COPYFILE_EXCL` fails when the file exists. */
    mode?: number;
    /** Copy only the paths that `filter` accepts. A call of `cpSync` rejects a promise. */
    filter?: (source: string, destination: string) => boolean | Promise<boolean>;
  }

  /** The options of `readSync` as an object. */
  export interface ReadSyncOptions {
    offset?: number;
    length?: number;
    position?: number | bigint | null;
  }

  /** The options of `writeSync` as an object. */
  export interface WriteSyncOptions {
    offset?: number;
    length?: number;
    position?: number | null;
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

  /** The options of `realpath`, `readlink`, and `mkdtemp`. */
  export interface EncodingOptions {
    encoding?: BufferEncoding | "buffer" | null;
  }

  /** The numbers of `Stats`. */
  export interface StatsFields {
    readonly dev: number;
    readonly mode: number;
    readonly nlink: number;
    readonly uid: number;
    readonly gid: number;
    readonly rdev: number;
    readonly blksize: number;
    readonly ino: number;
    readonly size: number;
    readonly blocks: number;
    readonly atimeMs: number;
    readonly mtimeMs: number;
    readonly ctimeMs: number;
    readonly birthtimeMs: number;
  }

  /** The facts of a path. Each time has its milliseconds and its `Date`. */
  export class Stats {
    constructor(fields: StatsFields);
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
    atime: Date;
    mtime: Date;
    ctime: Date;
    birthtime: Date;
    isFile(): boolean;
    isDirectory(): boolean;
    isSymbolicLink(): boolean;
    isFIFO(): boolean;
    isSocket(): boolean;
    isCharacterDevice(): boolean;
    isBlockDevice(): boolean;
  }

  /** An entry of a directory. */
  export class Dirent<Name extends string | Buffer = string> {
    /** The name of the entry. */
    name: Name;
    /** The directory of the entry. */
    parentPath: string;
    /** The entry `name` in `parentPath`, of the `UV_DIRENT_*` kind `type`: 1 file, 2 directory, 3 link, and so on. */
    constructor(name: Name, type: number, parentPath: string);
    isFile(): boolean;
    isDirectory(): boolean;
    isSymbolicLink(): boolean;
    isFIFO(): boolean;
    isSocket(): boolean;
    isCharacterDevice(): boolean;
    isBlockDevice(): boolean;
  }

  /** The flags of `open(2)`, the bits of `access(2)` and of a mode, and the flags of `copyFile`, of this system. */
  export const constants: Readonly<Record<string, number>>;

  export function accessSync(path: PathLike, mode?: number): void;
  /** `path` exists. A bad argument gives `false`. */
  export function existsSync(path: PathLike): boolean;
  export function statSync(path: PathLike, options?: StatSyncOptions): Stats | undefined;
  export function lstatSync(path: PathLike, options?: StatSyncOptions): Stats | undefined;
  export function fstatSync(fd: number, options?: StatOptions): Stats;
  /** The bytes of a file, or its text in an encoding. A number is a file descriptor, read from its position. */
  export function readFileSync(
    path: PathLike | number,
    options: BufferEncoding | { encoding: BufferEncoding; flag?: OpenMode },
  ): string;
  export function readFileSync(path: PathLike | number, options?: { encoding?: null; flag?: OpenMode } | null): Buffer;
  export function readFileSync(
    path: PathLike | number,
    options?: ReadFileOptions | BufferEncoding | null,
  ): string | Buffer;
  export function writeFileSync(
    path: PathLike | number,
    data: WriteData,
    options?: WriteFileOptions | BufferEncoding | null,
  ): void;
  export function appendFileSync(
    path: PathLike | number,
    data: WriteData,
    options?: WriteFileOptions | BufferEncoding | null,
  ): void;
  export function openSync(path: PathLike, flags?: OpenMode, mode?: Mode): number;
  export function closeSync(fd: number): void;
  /** Read into `buffer`, and give the count of the read bytes. */
  export function readSync(
    fd: number,
    buffer: ArrayBufferView,
    offset?: number | null,
    length?: number | null,
    position?: number | bigint | null,
  ): number;
  export function readSync(fd: number, buffer: ArrayBufferView, options?: ReadSyncOptions | null): number;
  /** Write with one call, and give the count of the written bytes. */
  export function writeSync(
    fd: number,
    buffer: ArrayBufferView,
    offset?: number | null,
    length?: number | null,
    position?: number | null,
  ): number;
  export function writeSync(fd: number, buffer: ArrayBufferView, options?: WriteSyncOptions | null): number;
  export function writeSync(fd: number, string: string, position?: number | null, encoding?: BufferEncoding): number;
  export function fsyncSync(fd: number): void;
  export function ftruncateSync(fd: number, length?: number): void;
  export function fchmodSync(fd: number, mode: Mode): void;
  export function futimesSync(fd: number, atime: TimeLike, mtime: TimeLike): void;
  export function truncateSync(path: PathLike, length?: number): void;
  /** The entries of a directory, by the bytes of their names. */
  export function readdirSync(path: PathLike, options: ReaddirOptions & { withFileTypes: true }): Dirent[];
  export function readdirSync(
    path: PathLike,
    options?: { encoding?: BufferEncoding | null; withFileTypes?: false; recursive?: boolean } | BufferEncoding | null,
  ): string[];
  export function readdirSync(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): ReaddirEntry[];
  /** Create a directory. A recursive call gives the first directory that it created. */
  export function mkdirSync(path: PathLike, options?: MkdirOptions | Mode): string | undefined;
  /** The option `recursive` is no longer supported: use `rmSync`. */
  export function rmdirSync(path: PathLike, options?: object): void;
  export function unlinkSync(path: PathLike): void;
  export function rmSync(path: PathLike, options?: RmOptions): void;
  export function renameSync(oldPath: PathLike, newPath: PathLike): void;
  /** Copy a file. The mode `COPYFILE_EXCL` fails when the destination exists. */
  export function copyFileSync(source: PathLike, destination: PathLike, mode?: number): void;
  export function cpSync(source: PathLike, destination: PathLike, options?: CopyOptions): void;
  /** The absolute path of a path without links. `native` calls `realpath(3)`, and a failure names `realpath`. */
  export const realpathSync: {
    (path: PathLike, options?: EncodingOptions | BufferEncoding | null): string | Buffer;
    native: (path: PathLike, options?: EncodingOptions | BufferEncoding | null) => string | Buffer;
  };
  export function readlinkSync(path: PathLike, options?: EncodingOptions | BufferEncoding | null): string | Buffer;
  export function symlinkSync(target: PathLike, path: PathLike, type?: string | null): void;
  export function linkSync(existingPath: PathLike, newPath: PathLike): void;
  export function chmodSync(path: PathLike, mode: Mode): void;
  export function chownSync(path: PathLike, uid: number, gid: number): void;
  export function lchownSync(path: PathLike, uid: number, gid: number): void;
  export function utimesSync(path: PathLike, atime: TimeLike, mtime: TimeLike): void;
  export function lutimesSync(path: PathLike, atime: TimeLike, mtime: TimeLike): void;
  /** Create a directory with `prefix` and 6 random characters, and give its path. */
  export function mkdtempSync(prefix: string, options?: EncodingOptions | BufferEncoding | null): string | Buffer;

  /** The callback form of an operation: the arguments of the promise form, then the callback. */
  export type CallbackForm<T extends unknown[] = []> = (...args: [...unknown[], Callback<T>]) => void;

  export const access: CallbackForm;
  export const stat: CallbackForm<[Stats]>;
  export const lstat: CallbackForm<[Stats]>;
  export const fstat: CallbackForm<[Stats]>;
  export const readFile: CallbackForm<[string | Buffer]>;
  export const writeFile: CallbackForm;
  export const appendFile: CallbackForm;
  export const open: CallbackForm<[number]>;
  export const close: CallbackForm;
  /** The forms of the arguments of `readSync`, and also `(fd, callback)` and `(fd, options, callback)`. */
  export const read: CallbackForm<[number, ArrayBufferView]>;
  export const write: CallbackForm<[number, WriteData]>;
  export const fsync: CallbackForm;
  export const ftruncate: CallbackForm;
  export const fchmod: CallbackForm;
  export const futimes: CallbackForm;
  export const truncate: CallbackForm;
  export const readdir: CallbackForm<[ReaddirEntry[]]>;
  export const mkdir: CallbackForm<[string | undefined]>;
  export const rmdir: CallbackForm;
  export const unlink: CallbackForm;
  export const rm: CallbackForm;
  export const rename: CallbackForm;
  export const copyFile: CallbackForm;
  export const cp: CallbackForm;
  export const realpath: CallbackForm<[string | Buffer]> & { native: CallbackForm<[string | Buffer]> };
  export const readlink: CallbackForm<[string | Buffer]>;
  export const symlink: CallbackForm;
  export const link: CallbackForm;
  export const chmod: CallbackForm;
  export const chown: CallbackForm;
  export const lchown: CallbackForm;
  export const utimes: CallbackForm;
  export const lutimes: CallbackForm;
  export const mkdtemp: CallbackForm<[string | Buffer]>;
  /** `callback` gets whether `path` exists. */
  export function exists(path: PathLike, callback: (exists: boolean) => void): void;

  export const promises: typeof import("node:fs/promises").default;

  const fs: Omit<typeof import("node:fs"), "default">;
  export default fs;
}

/** The operations of `node:fs` that give a promise. A bad argument rejects. */
declare module "node:fs/promises" {
  import type { Buffer, BufferEncoding } from "node:buffer";
  import type {
    CopyOptions,
    Dirent,
    EncodingOptions,
    MkdirOptions,
    Mode,
    OpenMode,
    PathLike,
    ReaddirEntry,
    ReaddirOptions,
    ReadFileOptions,
    ReadResult,
    RmOptions,
    StatOptions,
    Stats,
    TimeLike,
    WriteData,
    WriteFileOptions,
    WriteResult,
  } from "node:fs";

  export const constants: Readonly<Record<string, number>>;

  export function access(path: PathLike, mode?: number): Promise<void>;
  export function stat(path: PathLike, options?: StatOptions): Promise<Stats>;
  export function lstat(path: PathLike, options?: StatOptions): Promise<Stats>;
  /** The bytes of a file, or its text in an encoding. */
  export function readFile(
    path: PathLike | FileHandle,
    options: BufferEncoding | { encoding: BufferEncoding; flag?: OpenMode },
  ): Promise<string>;
  export function readFile(
    path: PathLike | FileHandle,
    options?: { encoding?: null; flag?: OpenMode } | null,
  ): Promise<Buffer>;
  export function readFile(
    path: PathLike | FileHandle,
    options?: ReadFileOptions | BufferEncoding | null,
  ): Promise<string | Buffer>;
  export function writeFile(
    path: PathLike | FileHandle,
    data: WriteData,
    options?: WriteFileOptions | BufferEncoding | null,
  ): Promise<void>;
  export function appendFile(
    path: PathLike | FileHandle,
    data: WriteData,
    options?: WriteFileOptions | BufferEncoding | null,
  ): Promise<void>;
  export function truncate(path: PathLike, length?: number): Promise<void>;
  /** The entries of a directory, by the bytes of their names. */
  export function readdir(path: PathLike, options: ReaddirOptions & { withFileTypes: true }): Promise<Dirent[]>;
  export function readdir(
    path: PathLike,
    options?: { encoding?: BufferEncoding | null; withFileTypes?: false; recursive?: boolean } | BufferEncoding | null,
  ): Promise<string[]>;
  export function readdir(path: PathLike, options?: ReaddirOptions | BufferEncoding | null): Promise<ReaddirEntry[]>;
  /** Create a directory. A recursive call gives the first directory that it created. */
  export function mkdir(path: PathLike, options?: MkdirOptions | Mode): Promise<string | undefined>;
  export function rmdir(path: PathLike, options?: object): Promise<void>;
  export function unlink(path: PathLike): Promise<void>;
  export function rm(path: PathLike, options?: RmOptions): Promise<void>;
  export function rename(oldPath: PathLike, newPath: PathLike): Promise<void>;
  export function copyFile(source: PathLike, destination: PathLike, mode?: number): Promise<void>;
  export function cp(source: PathLike, destination: PathLike, options?: CopyOptions): Promise<void>;
  /** The absolute path of a path without links. A failure names `realpath`, as in Node. */
  export function realpath(path: PathLike, options?: EncodingOptions | BufferEncoding | null): Promise<string | Buffer>;
  export function readlink(path: PathLike, options?: EncodingOptions | BufferEncoding | null): Promise<string | Buffer>;
  export function symlink(target: PathLike, path: PathLike, type?: string | null): Promise<void>;
  export function link(existingPath: PathLike, newPath: PathLike): Promise<void>;
  export function chmod(path: PathLike, mode: Mode): Promise<void>;
  export function chown(path: PathLike, uid: number, gid: number): Promise<void>;
  export function lchown(path: PathLike, uid: number, gid: number): Promise<void>;
  export function utimes(path: PathLike, atime: TimeLike, mtime: TimeLike): Promise<void>;
  export function lutimes(path: PathLike, atime: TimeLike, mtime: TimeLike): Promise<void>;
  export function mkdtemp(prefix: string, options?: EncodingOptions | BufferEncoding | null): Promise<string | Buffer>;

  /** An open file of `open`. `await using` closes it. Its operations run in the order of the calls. */
  export interface FileHandle {
    /** The file descriptor, or -1 after `close`. */
    readonly fd: number;
    /** Read into `buffer`, or into a new buffer of 16 KiB without one. */
    read: {
      <T extends ArrayBufferView>(
        buffer: T,
        offset?: number | null,
        length?: number | null,
        position?: number | bigint | null,
      ): Promise<ReadResult<T>>;
      <T extends ArrayBufferView>(
        buffer: T,
        options?: { offset?: number; length?: number; position?: number | bigint | null },
      ): Promise<ReadResult<T>>;
      (options?: {
        buffer?: ArrayBufferView;
        offset?: number;
        length?: number;
        position?: number | bigint | null;
      }): Promise<ReadResult<ArrayBufferView>>;
    };
    write: {
      <T extends ArrayBufferView>(
        data: T,
        offset?: number | null,
        length?: number | null,
        position?: number | null,
      ): Promise<WriteResult<T>>;
      <T extends ArrayBufferView>(
        data: T,
        options?: { offset?: number; length?: number; position?: number | null },
      ): Promise<WriteResult<T>>;
      <T extends string>(data: T, position?: number | null, encoding?: BufferEncoding): Promise<WriteResult<T>>;
    };
    readFile: (options?: ReadFileOptions | BufferEncoding | null) => Promise<string | Buffer>;
    writeFile: (data: WriteData, options?: WriteFileOptions | BufferEncoding | null) => Promise<void>;
    appendFile: (data: WriteData, options?: WriteFileOptions | BufferEncoding | null) => Promise<void>;
    stat: (options?: StatOptions) => Promise<Stats>;
    truncate: (length?: number) => Promise<void>;
    chmod: (mode: Mode) => Promise<void>;
    utimes: (atime: TimeLike, mtime: TimeLike) => Promise<void>;
    sync: () => Promise<void>;
    /** Close the descriptor after the operations that are running. A second call does nothing. */
    close: () => Promise<void>;
    [Symbol.asyncDispose]: () => Promise<void>;
  }

  /** Open a file. The default flags are `"r"`. */
  export function open(path: PathLike, flags?: OpenMode, mode?: Mode): Promise<FileHandle>;

  const promises: Omit<typeof import("node:fs/promises"), "default">;
  export default promises;
}
