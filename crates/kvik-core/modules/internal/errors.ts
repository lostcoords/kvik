/** The error of the failure record of a native, which `kvik:errors` has the classes of. */

import * as errors from "kvik:errors";

/** The classes of `kvik:errors` by name. */
const classes: ReadonlyMap<string, new (message: string) => Error> = new Map(Object.entries(errors));

/** The record of an error of the operating system that a native rejects with (`kvik_core::os::OsError`). */
interface OsErrorRecord {
  readonly name: string;
  readonly code?: string;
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
  const type = record.name === "TypeError" ? TypeError : (classes.get(record.name) ?? Error);
  const error = new type(record.message);
  if (record.code !== undefined) Object.assign(error, { code: record.code });
  return error;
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
  (Error as unknown as { captureStackTrace: (error: Error, hide: unknown) => void }).captureStackTrace(
    error,
    wrappedError,
  );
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
