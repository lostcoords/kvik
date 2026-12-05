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
interface SystemErrorRecord {
  readonly code: string;
  readonly errno: number;
  readonly description: string;
  readonly syscall: string;
  readonly path?: string;
  readonly dest?: string;
}

/** An error of the operating system, as Node gives it. */
export interface SystemError extends Error {
  errno: number;
  code: string;
  syscall: string;
  path?: string;
  dest?: string;
}

/**
 * The error of Node for what a native of a module of Node threw: an error stays, and a record becomes an `Error` with
 * the message `ENOENT: no such file or directory, open 'a.txt'` and the fields `errno`, `code`, `syscall`, `path`, and
 * `dest`, in the order of Node.
 *
 * @param failure The throw of a native.
 * @returns The value that the script gets.
 */
export function systemError(failure: unknown): unknown {
  if (failure instanceof Error) return failure;
  const record = failure as SystemErrorRecord;
  let message = `${record.code}: ${record.description}, ${record.syscall}`;
  if (record.path !== undefined) message += ` '${record.path}'`;
  if (record.dest !== undefined) message += ` -> '${record.dest}'`;
  const error = new Error(message) as SystemError;
  error.errno = record.errno;
  error.code = record.code;
  error.syscall = record.syscall;
  if (record.path !== undefined) error.path = record.path;
  if (record.dest !== undefined) error.dest = record.dest;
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

/**
 * The text of Node for a received value, as `ERR_INVALID_ARG_TYPE` ends: `Received undefined`, `Received type number (12.5)`.
 *
 * @param value The value.
 * @returns The text.
 */
function received(value: unknown): string {
  if (value === null || value === undefined) return `Received ${value}`;
  if (typeof value === "function") return `Received function ${value.name}`;
  if (typeof value === "object") {
    const name = (value as object).constructor?.name;
    return name === undefined ? "Received an instance of Object" : `Received an instance of ${name}`;
  }
  let shown = String(value);
  if (shown.length > 28) shown = `${shown.slice(0, 25)}...`;
  if (typeof value === "string") shown = `'${shown}'`;
  return `Received type ${typeof value} (${shown})`;
}

/** An error of Node with a code, such as `ERR_INVALID_ARG_TYPE`. */
export interface CodedError extends Error {
  code: string;
}

/**
 * The `TypeError` of Node with the code `ERR_INVALID_ARG_TYPE`.
 *
 * @param name The name of the argument, such as `path`.
 * @param expected The expected type, such as `of type string or an instance of Buffer or URL`.
 * @param value The received value.
 * @returns The error.
 */
export function invalidArgType(name: string, expected: string, value: unknown): CodedError {
  const error = new TypeError(`The "${name}" argument must be ${expected}. ${received(value)}`) as CodedError;
  error.code = "ERR_INVALID_ARG_TYPE";
  return error;
}

/**
 * The error of Node with the code `ERR_INVALID_ARG_VALUE`.
 *
 * @param name The name of the argument.
 * @param value The received value.
 * @param reason Why the value is not valid.
 * @returns The error.
 */
export function invalidArgValue(name: string, value: unknown, reason = "is invalid"): CodedError {
  const shown = typeof value === "string" ? `'${value}'` : String(value);
  const error = new TypeError(`The argument '${name}' ${reason}. Received ${shown}`) as CodedError;
  error.code = "ERR_INVALID_ARG_VALUE";
  return error;
}

/**
 * The `RangeError` of Node with the code `ERR_OUT_OF_RANGE`.
 *
 * @param name The name of the value.
 * @param range The range, such as `>= 0 && <= 4294967295`.
 * @param value The received value.
 * @returns The error.
 */
export function outOfRange(name: string, range: string, value: unknown): CodedError {
  const error = new RangeError(
    `The value of "${name}" is out of range. It must be ${range}. Received ${String(value)}`,
  ) as CodedError;
  error.code = "ERR_OUT_OF_RANGE";
  return error;
}
