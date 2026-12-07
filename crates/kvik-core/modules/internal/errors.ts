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
