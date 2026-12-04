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

/** The classes of this module by name. */
const classes: Readonly<Record<string, new (message: string) => Error>> = {
  AddrInUse,
  AddrNotAvailable,
  AlreadyExists,
  BadResource,
  BrokenPipe,
  ConnectionAborted,
  ConnectionRefused,
  ConnectionReset,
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
  UnexpectedEof,
  WouldBlock,
  WriteZero,
};

for (const [name, type] of Object.entries(classes)) type.prototype.name = name;

/** The record of an error of the operating system that a native rejects with (`kvik_core::os::OsError`). */
interface OsErrorRecord {
  readonly name: string;
  readonly code: string | undefined;
  readonly message: string;
}

/**
 * What a native rejected with, as the script gets it: an error stays, and a record becomes an instance of the class of
 * its name, with its `code`. The name `TypeError` gives a `TypeError`, and a name without a class gives an `Error`.
 *
 * @param failure The rejection of a native.
 * @returns The value that the script gets.
 */
export function osError(failure: unknown): unknown {
  if (failure instanceof Error) return failure;
  const record = failure as OsErrorRecord;
  const type = record.name === "TypeError" ? TypeError : (classes[record.name] ?? Error);
  const error = new type(record.message);
  if (record.code !== undefined) Object.assign(error, { code: record.code });
  return error;
}
