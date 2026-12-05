/**
 * The native module of `node:fs`: the file operations. Each one takes its arguments by position. A sync function
 * throws, and its `Async` twin rejects with, the record of `kvik:internal/errors` `systemError`. A relative path starts
 * in the working folder of the process. A file descriptor is the number of the system.
 */

declare module "kvik:internal/fs/native" {
  /** The facts of a path. Each time is in milliseconds since the epoch. */
  export interface Facts {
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

  /** An entry of a directory, with the `UV_DIRENT_*` number of its kind. */
  export interface Entry {
    readonly name: string;
    readonly kind: number;
  }

  /** The flags of `open(2)` and the bits of `access(2)` on this system, by the names of Node. */
  export function constants(): Record<string, number>;

  export function access(path: string, mode: number): undefined;
  export function accessAsync(path: string, mode: number): Promise<undefined>;
  /** The facts of `path`, of the target of a link when `follow`. */
  export function stat(path: string, follow: boolean): Facts;
  export function statAsync(path: string, follow: boolean): Promise<Facts>;
  export function fstat(fd: number): Facts;
  export function fstatAsync(fd: number): Promise<Facts>;
  /** The bytes of the file at `path`, opened with the bits `flags`. */
  export function readFile(path: string, flags: number): Uint8Array;
  export function readFileAsync(path: string, flags: number): Promise<Uint8Array>;
  /** At most `length` bytes of `fd` from `position`, or from its position when `null`. Without `length`, each byte to the end. */
  export function readFd(fd: number, length: number | undefined, position: number | null): Uint8Array;
  export function readFdAsync(fd: number, length: number | undefined, position: number | null): Promise<Uint8Array>;
  /** Write each byte of `data` to the file at `path`, opened with the bits `flags` and the permissions `mode`. */
  export function writeFile(path: string, data: Uint8Array, flags: number, mode: number): undefined;
  export function writeFileAsync(path: string, data: Uint8Array, flags: number, mode: number): Promise<undefined>;
  /** Write `data` to `fd` with one call, at `position`, or at its position when `null`, and give the written count. */
  export function writeFd(fd: number, data: Uint8Array, position: number | null): number;
  export function writeFdAsync(fd: number, data: Uint8Array, position: number | null): Promise<number>;
  /** The descriptor of the file at `path`, opened with the bits `flags` and the permissions `mode` of a new file. */
  export function open(path: string, flags: number, mode: number): number;
  export function openAsync(path: string, flags: number, mode: number): Promise<number>;
  export function close(fd: number): undefined;
  export function closeAsync(fd: number): Promise<undefined>;
  export function fsync(fd: number): undefined;
  export function fsyncAsync(fd: number): Promise<undefined>;
  export function ftruncate(fd: number, length: number): undefined;
  export function ftruncateAsync(fd: number, length: number): Promise<undefined>;
  export function fchmod(fd: number, mode: number): undefined;
  export function fchmodAsync(fd: number, mode: number): Promise<undefined>;
  export function truncate(path: string, length: number): undefined;
  export function truncateAsync(path: string, length: number): Promise<undefined>;
  /** The entries of the directory at `path`, by the bytes of their names. */
  export function readdir(path: string): Entry[];
  export function readdirAsync(path: string): Promise<Entry[]>;
  /** Create a directory. A recursive call gives the first directory that it created. */
  export function mkdir(path: string, recursive: boolean, mode: number): string | undefined;
  export function mkdirAsync(path: string, recursive: boolean, mode: number): Promise<string | undefined>;
  export function rmdir(path: string): undefined;
  export function rmdirAsync(path: string): Promise<undefined>;
  export function unlink(path: string): undefined;
  export function unlinkAsync(path: string): Promise<undefined>;
  /** Remove the file, the link, or the directory and its entries at `path`. */
  export function rmTree(path: string): undefined;
  export function rmTreeAsync(path: string): Promise<undefined>;
  export function rename(source: string, destination: string): undefined;
  export function renameAsync(source: string, destination: string): Promise<undefined>;
  /** Copy a file. An `exclusive` copy fails when `destination` exists. */
  export function copyFile(source: string, destination: string, exclusive: boolean): undefined;
  export function copyFileAsync(source: string, destination: string, exclusive: boolean): Promise<undefined>;
  export function realpath(path: string): string;
  export function realpathAsync(path: string): Promise<string>;
  export function readlink(path: string): string;
  export function readlinkAsync(path: string): Promise<string>;
  export function symlink(target: string, path: string): undefined;
  export function symlinkAsync(target: string, path: string): Promise<undefined>;
  export function link(existing: string, path: string): undefined;
  export function linkAsync(existing: string, path: string): Promise<undefined>;
  export function chmod(path: string, mode: number): undefined;
  export function chmodAsync(path: string, mode: number): Promise<undefined>;
  /** Set the owner and the group, of the target of a link when `follow`. */
  export function chown(path: string, uid: number, gid: number, follow: boolean): undefined;
  export function chownAsync(path: string, uid: number, gid: number, follow: boolean): Promise<undefined>;
  /** Set the times, in seconds since the epoch, of the target of a link when `follow`. */
  export function utimes(path: string, atime: number, mtime: number, follow: boolean): undefined;
  export function utimesAsync(path: string, atime: number, mtime: number, follow: boolean): Promise<undefined>;
  export function futimes(fd: number, atime: number, mtime: number): undefined;
  export function futimesAsync(fd: number, atime: number, mtime: number): Promise<undefined>;
  /** Create a directory with `prefix` and 6 random characters, and give its path. */
  export function mkdtemp(prefix: string): string;
  export function mkdtempAsync(prefix: string): Promise<string>;
}
