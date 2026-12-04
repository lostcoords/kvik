/** The code of the public module `kvik:fs`. Its declaration is `types/fs.d.ts`, and `type-tests/modules.ts` compares the two. */

import type {
  DirEntry,
  FileOptions,
  MkdirOptions,
  ReadFileOptions,
  ReadTextFileOptions,
  RemoveOptions,
  WriteFileOptions,
} from "kvik:fs";
import { osError } from "kvik:internal/errors";
import {
  fsMkdir,
  fsReadDir,
  fsReadFile,
  fsReadTextFile,
  fsRemove,
  fsRename,
  fsStat,
  fsWriteFile,
} from "kvik:internal/fs/native";
import type { Operation } from "kvik:internal/native";
import { underSignal } from "kvik:internal/web/events";
import { usvString } from "kvik:internal/web/webidl";

/**
 * Run the operation of `start` under `signal`. An aborted signal rejects before the start, and an abort during the
 * operation stops it at its next check. A failure record becomes the error of `kvik:errors` that Deno throws.
 */
async function run<T>(signal: AbortSignal | undefined, start: () => Operation<T>): Promise<T> {
  try {
    return await underSignal(signal, start);
  } catch (error) {
    throw signal?.aborted === true ? signal.reason : osError(error);
  }
}

/**
 * `value` when it is an integer from `min` to `max`, as the checks of Deno and Node do: a `TypeError` for a value that
 * is no number, and a `RangeError` for NaN, a fraction, or a number out of range.
 *
 * @param name The name of the option, for the message.
 * @param value The value to check.
 * @param min The least value.
 * @param max The greatest value.
 * @returns `value`.
 */
function integerOf(name: string, value: unknown, min: number, max: number): number {
  if (typeof value !== "number") throw new TypeError(`The option ${name} must be a number, got: ${String(value)}`);
  if (!Number.isInteger(value) || value < min || value > max) {
    throw new RangeError(`The option ${name} must be an integer from ${min} to ${max}, got: ${value}`);
  }
  return value;
}

/** The greatest `mode`: the permission bits, the set-user-id, the set-group-id, and the sticky bit. */
const MAX_MODE = 0o7777;

/** `mode` checked as the permissions of a file, or `undefined` when it is missing. */
function modeOf(mode: number | undefined): number | undefined {
  return mode === undefined ? undefined : integerOf("mode", mode, 0, MAX_MODE);
}

export async function readFile(path: string, options: ReadFileOptions = {}): Promise<Uint8Array> {
  const { folder, signal, position = 0, length } = options;
  integerOf("position", position, 0, Number.MAX_SAFE_INTEGER);
  if (length !== undefined) integerOf("length", length, 0, Number.MAX_SAFE_INTEGER);
  return await run(signal, () => fsReadFile(path, folder, position, length));
}

export async function readTextFile(path: string, options: ReadTextFileOptions = {}): Promise<string> {
  const { folder, signal, fatal = false } = options;
  return await run(signal, () => fsReadTextFile(path, folder, fatal));
}

/** The write of the bytes `data` with the options of a write. */
async function writeData(path: string, data: Uint8Array, options: WriteFileOptions = {}): Promise<void> {
  const { folder, signal, append = false, atomic = false, create = true, createNew = false, mode } = options;
  if (atomic && append) throw new TypeError("the options atomic and append exclude each other");
  if (atomic && createNew) throw new TypeError("the options atomic and createNew exclude each other");
  if (atomic && !create) throw new TypeError("an atomic write needs create");
  const permissions = modeOf(mode);
  const placement = atomic ? "atomic" : append ? "append" : "replace";
  const creation = createNew ? "new" : create ? "create" : "existing";
  await run(signal, () => fsWriteFile(path, folder, data, placement, creation, permissions));
}

export async function writeFile(path: string, data: Uint8Array, options?: WriteFileOptions): Promise<void> {
  if (!(data instanceof Uint8Array)) throw new TypeError("The data of writeFile must be a Uint8Array");
  await writeData(path, data, options);
}

export async function writeTextFile(path: string, text: string, options?: WriteFileOptions): Promise<void> {
  await writeData(path, new TextEncoder().encode(usvString(text)), options);
}

export async function* readDir(path: string, options: FileOptions = {}): AsyncGenerator<DirEntry, void> {
  const { folder, signal } = options;
  const entries = await run(signal, () => fsReadDir(path, folder));
  yield* entries.sort((first, second) => (first.name < second.name ? -1 : first.name > second.name ? 1 : 0));
}

/** The facts of `path`, through or without a follow of a symbolic link. */
async function info(path: string, options: FileOptions, follow: boolean) {
  const { folder, signal } = options;
  const facts = await run(signal, () => fsStat(path, folder, follow));
  return {
    isFile: facts.isFile,
    isDirectory: facts.isDirectory,
    isSymlink: facts.isSymlink,
    size: facts.size,
    mtime: facts.mtime === undefined ? null : new Date(facts.mtime),
  };
}

export async function stat(path: string, options: FileOptions = {}) {
  return await info(path, options, true);
}

export async function lstat(path: string, options: FileOptions = {}) {
  return await info(path, options, false);
}

export async function mkdir(path: string, options: MkdirOptions = {}): Promise<void> {
  const { folder, signal, recursive = false, mode } = options;
  const permissions = modeOf(mode);
  await run(signal, () => fsMkdir(path, folder, recursive, permissions));
}

export async function remove(path: string, options: RemoveOptions = {}): Promise<void> {
  const { folder, signal, recursive = false, force = false } = options;
  await run(signal, () => fsRemove(path, folder, recursive, force));
}

export async function rename(source: string, destination: string, options: FileOptions = {}): Promise<void> {
  const { folder, signal } = options;
  await run(signal, () => fsRename(source, destination, folder));
}
