/**
 * The error classes of `Deno.errors`, which `kvik:errors` exports, and the error of the failure record of a native.
 * Each class has the name of Deno, and an error of the operating system also has the POSIX name as `code`.
 */

export class NotFound extends Error {}
export class PermissionDenied extends Error {}
export class ConnectionRefused extends Error {}
export class ConnectionReset extends Error {}
export class ConnectionAborted extends Error {}
export class NotConnected extends Error {}
export class AddrInUse extends Error {}
export class AddrNotAvailable extends Error {}
export class BrokenPipe extends Error {}
export class AlreadyExists extends Error {}
export class InvalidData extends Error {}
export class TimedOut extends Error {}
export class Interrupted extends Error {}
export class WouldBlock extends Error {}
export class WriteZero extends Error {}
export class UnexpectedEof extends Error {}
export class BadResource extends Error {}
export class FilesystemLoop extends Error {}
export class IsADirectory extends Error {}
export class NetworkUnreachable extends Error {}
export class NotADirectory extends Error {}

/** The classes by name, with the classes of the language that a native can name. */
const classes: Readonly<Record<string, new (message: string) => Error>> = {
  AddrInUse,
  AddrNotAvailable,
  AlreadyExists,
  BadResource,
  BrokenPipe,
  ConnectionAborted,
  ConnectionRefused,
  ConnectionReset,
  Error,
  FilesystemLoop,
  Interrupted,
  InvalidData,
  IsADirectory,
  NetworkUnreachable,
  NotADirectory,
  NotConnected,
  NotFound,
  PermissionDenied,
  TimedOut,
  TypeError,
  UnexpectedEof,
  WouldBlock,
  WriteZero,
};

for (const [name, type] of Object.entries(classes)) {
  if (type !== Error && type !== TypeError) type.prototype.name = name;
}

/** The record of an error of the operating system that a native rejects with (`kvik_core::os::OsError`). */
export interface OsErrorRecord {
  readonly name: string;
  readonly code: string | undefined;
  readonly message: string;
}

/**
 * The error of `record`: an instance of the class of its name, with its `code`.
 *
 * @param record The record of a native.
 * @returns The error that the script gets.
 */
export function osError(record: OsErrorRecord): Error {
  const error = new (classes[record.name] ?? Error)(record.message);
  if (record.code !== undefined) Object.assign(error, { code: record.code });
  return error;
}
