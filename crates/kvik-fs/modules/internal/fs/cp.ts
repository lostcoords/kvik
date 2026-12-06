/**
 * `cp` and `cpSync`. One plan of the copy yields each operation of the native module and each call of the filter, and
 * gets its result. The two drivers run the plan: one with the sync natives, and one with the async natives and a filter
 * that may give a promise.
 */

import { systemError } from "kvik:internal/errors";
import type { PathLike } from "kvik:internal/fs/core";
import { bitsOf, pathOf, Stats, validateBoolean } from "kvik:internal/fs/core";
import * as native from "kvik:internal/fs/native";
import { coded, describe, invalidArgType } from "kvik:internal/node/errors";
import { validateObject } from "kvik:internal/node/validators";
import { dirname, isAbsolute, join, parse, resolve, sep } from "node:path";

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
  /** Copy only the paths that `filter` accepts. */
  filter?: (source: string, destination: string) => boolean | Promise<boolean>;
}

/** The options of a copy, checked, and which form runs it. */
interface Settings extends Required<Omit<CopyOptions, "filter">> {
  filter?: CopyOptions["filter"];
  sync: boolean;
}

/** An operation of the plan: the name of a native, such as `copyFile`, or `filter`, and its arguments. */
type Step = [name: string, ...args: unknown[]];

/** The steps of a plan, which get the results. */
type Plan<T = void> = Generator<Step, T, unknown>;

/** The result of the operation `name` of the native module. */
function* call<T>(name: string, ...args: unknown[]): Plan<T> {
  return (yield [name, ...args]) as T;
}

/** The errors of `cp` that wrap a failure of the system: the code of Node, its text, the code of the failure, and its number. */
const KINDS = {
  same: ["ERR_FS_CP_EINVAL", "Invalid src or dest", "EINVAL", 22],
  directoryToFile: ["ERR_FS_CP_DIR_TO_NON_DIR", "Cannot overwrite non-directory with directory", "EISDIR", 21],
  fileToDirectory: ["ERR_FS_CP_NON_DIR_TO_DIR", "Cannot overwrite directory with non-directory", "ENOTDIR", 20],
  directory: ["ERR_FS_EISDIR", "Path is a directory", "EISDIR", 21],
  exists: ["ERR_FS_CP_EEXIST", "Target already exists", "EEXIST", 17],
  symlink: ["ERR_FS_CP_SYMLINK_TO_SUBDIRECTORY", "Cannot overwrite symlink in subdirectory of self", "EINVAL", 22],
  socket: ["ERR_FS_CP_SOCKET", "Cannot copy a socket file", "EINVAL", 22],
  fifo: ["ERR_FS_CP_FIFO_PIPE", "Cannot copy a FIFO pipe", "EINVAL", 22],
  unknown: ["ERR_FS_CP_UNKNOWN", "Cannot copy an unknown file type", "EINVAL", 22],
} as const;

/**
 * The error of Node for a copy that fails: the `SystemError` of Node that wraps a failure, with the code, `info`, and
 * message of the kind, or for `cpSync` with `syncMessage` a plain error with the code and that message, as Node does.
 */
function failure(
  settings: Settings,
  kind: keyof typeof KINDS,
  path: string,
  message: string,
  syncMessage?: string,
): unknown {
  const [code, text, name, errno] = KINDS[kind];
  if (settings.sync && syncMessage !== undefined) return coded(Error, code, syncMessage);
  return systemError({ code: name, errno: -errno, description: message, syscall: "cp", path, wrapper: { code, text } });
}

/** The checked options of `cp`. */
function settingsOf(options: unknown, sync: boolean): Settings {
  if (options !== undefined) validateObject(options, "options");
  const settings = {
    dereference: false,
    errorOnExist: false,
    force: true,
    preserveTimestamps: false,
    recursive: false,
    verbatimSymlinks: false,
    ...options,
    sync,
  } as Settings;
  for (const name of [
    "dereference",
    "errorOnExist",
    "force",
    "preserveTimestamps",
    "recursive",
    "verbatimSymlinks",
  ] as const) {
    validateBoolean(settings[name], `options.${name}`);
  }
  settings.mode = bitsOf(settings.mode);
  if (settings.dereference && settings.verbatimSymlinks) {
    throw coded(
      TypeError,
      "ERR_INCOMPATIBLE_OPTION_PAIR",
      'Option "dereference" cannot be used in combination with option "verbatimSymlinks"',
    );
  }
  if (settings.filter !== undefined && typeof settings.filter !== "function") {
    throw invalidArgType("options.filter", "of type function", settings.filter);
  }
  return settings;
}

/** The two paths name the same file. */
function identical(first: Stats, second: Stats): boolean {
  return second.ino !== 0 && second.dev !== 0 && first.ino === second.ino && first.dev === second.dev;
}

/** `destination` is inside `source`, by the text of the paths. */
function isInside(source: string, destination: string): boolean {
  const names = (path: string) => resolve(path).split(sep).filter(Boolean);
  const inside = names(destination);
  return names(source).every((name, index) => inside[index] === name);
}

/** The facts of `path`, or `undefined` when it is missing. */
function* statOf(path: string, settings: Settings, optional: boolean): Plan<Stats | undefined> {
  try {
    return new Stats(yield* call<native.Facts>("stat", path, settings.dereference));
  } catch (error) {
    if (optional && (error as { code?: string }).code === "ENOENT") return undefined;
    throw error;
  }
}

/** The facts of the two paths of a copy, after the filter and the checks of the paths, or `undefined` for a skip. */
function* check(source: string, destination: string, settings: Settings): Plan<[Stats, Stats | undefined] | undefined> {
  if (settings.filter !== undefined && !(yield ["filter", source, destination])) return undefined;
  const from = (yield* statOf(source, settings, false)) as Stats;
  const to = yield* statOf(destination, settings, true);
  if (to !== undefined) {
    if (identical(from, to)) {
      throw failure(
        settings,
        "same",
        destination,
        "src and dest cannot be the same",
        `src and dest cannot be the same ${destination}`,
      );
    }
    if (from.isDirectory() && !to.isDirectory()) {
      throw failure(
        settings,
        "directoryToFile",
        destination,
        `cannot overwrite non-directory ${destination} with directory ${source}`,
        `Cannot overwrite non-directory ${destination} with directory ${source}`,
      );
    }
    if (!from.isDirectory() && to.isDirectory()) {
      throw failure(
        settings,
        "fileToDirectory",
        destination,
        `cannot overwrite directory ${destination} with non-directory ${source}`,
        `Cannot overwrite directory ${destination} with non-directory ${source}`,
      );
    }
  }
  if (from.isDirectory() && isInside(source, destination)) {
    throw failure(
      settings,
      "same",
      destination,
      `cannot copy ${source} to a subdirectory of self ${destination}`,
      `Cannot copy ${source}/ to a subdirectory of self ${destination}`,
    );
  }
  return [from, to];
}

/** Fail when a parent of `destination` is `source`, which a copy would fill without an end. */
function* checkParents(source: string, from: Stats, destination: string, settings: Settings): Plan {
  const top = resolve(dirname(source));
  for (let parent = resolve(dirname(destination)); parent !== top && parent !== parse(parent).root; ) {
    const to = yield* statOf(parent, { ...settings, dereference: true }, true);
    if (to === undefined) return;
    if (identical(from, to)) {
      throw failure(settings, "same", destination, `cannot copy ${source} to a subdirectory of self ${destination}`);
    }
    parent = resolve(dirname(parent));
  }
}

/** Give `destination` the times of `source`. */
function* copyTimes(source: string, destination: string): Plan {
  const facts = yield* call<native.Facts>("stat", source, true);
  yield ["utimes", destination, (facts[10] ?? 0) / 1000, (facts[11] ?? 0) / 1000, true];
}

/** Copy the file at `source` that has the facts `from`. */
function* copyFile(source: string, destination: string, from: Stats, exists: boolean, settings: Settings): Plan {
  if (exists) {
    if (!settings.force) {
      if (settings.errorOnExist) {
        throw failure(settings, "exists", destination, `${destination} already exists`);
      }
      return;
    }
    yield ["unlink", destination];
  }
  yield ["copyFile", source, destination, (settings.mode & 1) !== 0];
  if (settings.preserveTimestamps) {
    if ((from.mode & 0o200) === 0) yield ["chmod", destination, from.mode | 0o200];
    yield* copyTimes(source, destination);
  }
  yield ["chmod", destination, from.mode];
}

/** Copy the directory at `source`, and its entries. */
function* copyDirectory(source: string, destination: string, from: Stats, exists: boolean, settings: Settings): Plan {
  if (!exists) yield ["mkdir", destination, false, 0o777];
  else if (settings.errorOnExist && !settings.force) {
    throw failure(settings, "exists", destination, `${destination} already exists`);
  }
  const entries = yield* call<string[]>("readdir", source, false);
  for (let index = 0; index < entries.length; index += 3) {
    const name = entries[index + 1] ?? "";
    const inner = [join(source, name), join(destination, name)] as const;
    const checked = yield* check(...inner, settings);
    if (checked !== undefined) yield* copyEntry(...inner, checked[0], checked[1] !== undefined, settings);
  }
  if (settings.preserveTimestamps) yield* copyTimes(source, destination);
  if (!exists) yield ["chmod", destination, from.mode];
}

/** Copy the link at `source`: a link to the same target, which is an absolute path unless `verbatimSymlinks`. */
function* copyLink(source: string, destination: string, exists: boolean, settings: Settings): Plan {
  let target = yield* call<string>("readlink", source);
  if (!settings.verbatimSymlinks && !isAbsolute(target)) target = resolve(dirname(source), target);
  if (!exists) {
    yield ["symlink", target, destination];
    return;
  }
  let current: string;
  try {
    current = yield* call<string>("readlink", destination);
  } catch (error) {
    if ((error as { code?: string }).code !== "EINVAL") throw error;
    yield ["symlink", target, destination];
    return;
  }
  current = resolve(dirname(destination), current);
  const points = yield* statOf(source, { ...settings, dereference: true }, false);
  if (points?.isDirectory() && isInside(target, current)) {
    throw failure(settings, "same", destination, `cannot copy ${target} to a subdirectory of self ${current}`);
  }
  if (points?.isDirectory() && isInside(current, target)) {
    throw failure(settings, "symlink", destination, `cannot overwrite ${current} with ${target}`);
  }
  yield ["unlink", destination];
  yield ["symlink", target, destination];
}

/** Copy what is at `source`, which has the facts `from`, by its kind. */
function* copyEntry(source: string, destination: string, from: Stats, exists: boolean, settings: Settings): Plan {
  if (from.isDirectory()) {
    if (!settings.recursive) {
      throw failure(
        settings,
        "directory",
        source,
        `${source} is a directory (not copied)`,
        `Recursive option not enabled, cannot copy a directory: ${source}/`,
      );
    }
    yield* copyDirectory(source, destination, from, exists, settings);
  } else if (from.isFile() || from.isCharacterDevice() || from.isBlockDevice()) {
    yield* copyFile(source, destination, from, exists, settings);
  } else if (from.isSymbolicLink()) {
    yield* copyLink(source, destination, exists, settings);
  } else {
    const kind = from.isSocket() ? "socket" : from.isFIFO() ? "fifo" : "unknown";
    const text = KINDS[kind][1];
    throw failure(settings, kind, destination, `${text.charAt(0).toLowerCase()}${text.slice(1)}: ${destination}`);
  }
}

/** The plan of `cp`: check the paths, make the parent of `destination`, and copy. */
function* copyPlan(source: string, destination: string, settings: Settings): Plan {
  const checked = yield* check(source, destination, settings);
  if (checked === undefined) return;
  yield* checkParents(source, checked[0], destination, settings);
  yield ["mkdir", dirname(destination), true, 0o777];
  yield* copyEntry(source, destination, checked[0], checked[1] !== undefined, settings);
}

/** The native function of the step `name`. */
function nativeOf(name: string, suffix: string): (...args: unknown[]) => unknown {
  return (native as unknown as Record<string, (...args: unknown[]) => unknown>)[name + suffix] as (
    ...args: unknown[]
  ) => unknown;
}

/**
 * `cpSync`: copy `source` to `destination`.
 *
 * @param source The path of a file, a link, or a directory.
 * @param destination The path of the copy.
 * @param options The options.
 */
export function cpSync(source: PathLike, destination: PathLike, options?: CopyOptions): void {
  const settings = settingsOf(options, true);
  const plan = copyPlan(pathOf(source, "src"), pathOf(destination, "dest"), settings);
  let step = plan.next();
  while (step.done !== true) {
    const [name, ...args] = step.value;
    let result: unknown;
    try {
      if (name === "filter") {
        result = (settings.filter as NonNullable<Settings["filter"]>)(args[0] as string, args[1] as string);
        if (result instanceof Promise) {
          throw coded(
            TypeError,
            "ERR_INVALID_RETURN_VALUE",
            `Expected boolean to be returned from the "filter" function but got ${describe(result)}.`,
          );
        }
      } else {
        result = nativeOf(name, "")(...args);
      }
    } catch (error) {
      step = plan.throw(systemError(error));
      continue;
    }
    step = plan.next(result);
  }
}

/**
 * `cp`: copy `source` to `destination`.
 *
 * @param source The path of a file, a link, or a directory.
 * @param destination The path of the copy.
 * @param options The options.
 * @returns A promise that settles when the copy is done.
 */
export function cp(source: PathLike, destination: PathLike, options?: CopyOptions): Promise<void> {
  const settings = settingsOf(options, false);
  const plan = copyPlan(pathOf(source, "src"), pathOf(destination, "dest"), settings);
  return (async () => {
    let step = plan.next();
    while (step.done !== true) {
      const [name, ...args] = step.value;
      let result: unknown;
      try {
        result =
          name === "filter"
            ? await (settings.filter as NonNullable<Settings["filter"]>)(args[0] as string, args[1] as string)
            : await nativeOf(name, "Async")(...args);
      } catch (error) {
        step = plan.throw(systemError(error));
        continue;
      }
      step = plan.next(result);
    }
  })();
}
