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

/** The record of an error of the operating system that a native of a module of Node throws (`kvik_core::os::SystemError`). */
export interface SystemErrorRecord {
  readonly code: string;
  readonly errno: number;
  readonly description: string;
  readonly syscall: string;
  readonly path?: string;
  readonly dest?: string;
  /** The error of Node that wraps the failure, such as `ERR_FS_EISDIR`. */
  readonly wrapper?: { readonly code: string; readonly text: string };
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

/** The wrapper of an `EISDIR` of `rm`, as Node gives it. */
const RM_DIRECTORY = { code: "ERR_FS_EISDIR", text: "Path is a directory" };

/** The class of an error of Node that wraps a failure of the system. */
class SystemError extends Error {}
Object.defineProperty(SystemError.prototype, "name", { value: "SystemError", writable: true, configurable: true });

/**
 * The error of Node for what a native of a module of Node threw: an error stays, and a record becomes an `Error` with
 * the message `ENOENT: no such file or directory, open 'a.txt'` and the fields `errno`, `code`, `syscall`, `path`, and
 * `dest`, in the order of Node. A record with a `wrapper`, and an `EISDIR` of `rm`, becomes the `SystemError` of Node with that code, its `info`,
 * and the message `Path is a directory: rm returned EISDIR (is a directory) a`, with the positive `errno`.
 *
 * @param failure The throw of a native.
 * @returns The value that the script gets.
 */
export function systemError(failure: unknown): unknown {
  if (failure instanceof Error) return failure;
  const record = failure as SystemErrorRecord;
  let error: ErrnoError;
  const wrapper = record.wrapper ?? (record.syscall === "rm" && record.code === "EISDIR" ? RM_DIRECTORY : undefined);
  if (wrapper === undefined) {
    let message = `${record.code}: ${record.description}, ${record.syscall}`;
    if (record.path !== undefined) message += ` '${record.path}'`;
    if (record.dest !== undefined) message += ` -> '${record.dest}'`;
    error = new Error(message) as ErrnoError;
    error.errno = record.errno;
    error.code = record.code;
  } else {
    const description = wrapper === RM_DIRECTORY ? "is a directory" : record.description;
    error = new SystemError(
      `${wrapper.text}: ${record.syscall} returned ${record.code} (${description}) ${record.path}`,
    ) as ErrnoError;
    error.code = wrapper.code;
    error.info = {
      message: description,
      path: record.path,
      syscall: record.syscall,
      errno: -record.errno,
      code: record.code,
    };
    error.errno = -record.errno;
  }
  error.syscall = record.syscall;
  if (record.path !== undefined) error.path = record.path;
  if (record.dest !== undefined) error.dest = record.dest;
  (Error as unknown as { captureStackTrace: (error: Error, hide: unknown) => void }).captureStackTrace(
    error,
    systemError,
  );
  return error;
}

/**
 * Run `call`, a call of a native of a module of Node, and throw the error of Node for its throw.
 *
 * @param call The call.
 * @returns The value of the call.
 */
export function system<T>(call: () => T): T {
  try {
    return call();
  } catch (failure) {
    throw systemError(failure);
  }
}

/**
 * Await `promise`, the promise of a native of a module of Node, and reject with the error of Node for its rejection.
 *
 * @param promise The promise.
 * @returns The value of the promise.
 */
export async function systemAsync<T>(promise: Promise<T>): Promise<T> {
  try {
    return await promise;
  } catch (failure) {
    throw systemError(failure);
  }
}
