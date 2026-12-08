/**
 * The code of `node:path/posix`, which `node:path` re-exports, linked with `win32`.
 */

import { cwd } from "kvik:internal/node/native";
import * as windows from "kvik:internal/node/path_win32";
import { validateObject, validateString } from "kvik:internal/node/validators";

export interface ParsedPath {
  root: string;
  dir: string;
  base: string;
  ext: string;
  name: string;
}

export interface FormatInputPathObject {
  root?: string;
  dir?: string;
  base?: string;
  ext?: string;
  name?: string;
}

export interface PlatformPath {
  resolve: (...paths: string[]) => string;
  normalize: (path: string) => string;
  isAbsolute: (path: string) => boolean;
  join: (...paths: string[]) => string;
  relative: (from: string, to: string) => string;
  toNamespacedPath: (path: string) => string;
  dirname: (path: string) => string;
  basename: (path: string, suffix?: string) => string;
  extname: (path: string) => string;
  format: (pathObject: FormatInputPathObject) => string;
  parse: (path: string) => ParsedPath;
  readonly sep: "/" | "\\";
  readonly delimiter: ":" | ";";
  readonly posix: PlatformPath;
  readonly win32: PlatformPath;
}

const SLASH = 0x2f;

/**
 * `path` with each `.` and `..` segment resolved and each run of slashes made one. A path above the root keeps its
 * `..` segments only with `allowAboveRoot`.
 *
 * @param path The path.
 * @param allowAboveRoot Keep the `..` segments that leave the start of a relative path.
 */
function normalizeString(path: string, allowAboveRoot: boolean): string {
  const stack: string[] = [];
  for (const segment of path.split("/")) {
    if (segment === "" || segment === ".") continue;
    if (segment !== "..") stack.push(segment);
    else if (stack.length > 0 && stack[stack.length - 1] !== "..") stack.pop();
    else if (allowAboveRoot) stack.push("..");
  }
  return stack.join("/");
}

/**
 * The absolute path of the segments, from the right to the first absolute one, then the working folder.
 *
 * @param paths The segments.
 */
export function resolve(...paths: string[]): string {
  let resolved = "";
  for (let index = paths.length - 1; index >= 0 && resolved.charCodeAt(0) !== SLASH; index--) {
    const segment = paths[index];
    validateString(segment, `paths[${index}]`);
    if (segment.length > 0) resolved = `${segment}/${resolved}`;
  }
  if (resolved.charCodeAt(0) !== SLASH) resolved = `${cwd()}/${resolved}`;
  return `/${normalizeString(resolved, false)}`;
}

/**
 * `path` without `.`, `..`, and repeated slashes. A trailing slash stays.
 *
 * @param path The path.
 */
export function normalize(path: string): string {
  validateString(path, "path");
  if (path.length === 0) return ".";
  const isAbsolute = path.charCodeAt(0) === SLASH;
  const trailingSeparator = path.charCodeAt(path.length - 1) === SLASH;
  let normalized = normalizeString(path, !isAbsolute);
  if (normalized.length === 0) {
    if (isAbsolute) return "/";
    return trailingSeparator ? "./" : ".";
  }
  if (trailingSeparator) normalized += "/";
  return isAbsolute ? `/${normalized}` : normalized;
}

/**
 * `path` starts with a slash.
 *
 * @param path The path.
 */
export function isAbsolute(path: string): boolean {
  validateString(path, "path");
  return path.length > 0 && path.charCodeAt(0) === SLASH;
}

/**
 * The normalized path of the segments joined with slashes.
 *
 * @param paths The segments.
 */
export function join(...paths: string[]): string {
  if (paths.length === 0) return ".";
  const segments: string[] = [];
  for (const segment of paths) {
    validateString(segment, "path");
    if (segment.length > 0) segments.push(segment);
  }
  if (segments.length === 0) return ".";
  return normalize(segments.join("/"));
}

/**
 * The relative path from `from` to `to`, both resolved first.
 *
 * @param from The start.
 * @param to The target.
 */
export function relative(from: string, to: string): string {
  validateString(from, "from");
  validateString(to, "to");
  const source = resolve(from).split("/").filter(Boolean);
  const target = resolve(to).split("/").filter(Boolean);
  let common = 0;
  while (common < Math.min(source.length, target.length) && source[common] === target[common]) common++;
  return [...source.slice(common).map(() => ".."), ...target.slice(common)].join("/");
}

/**
 * `path`, as POSIX needs no namespace.
 *
 * @param path The path.
 */
export function toNamespacedPath(path: string): string {
  return path;
}

/**
 * The folder of `path`: all but its last segment.
 *
 * @param path The path.
 */
export function dirname(path: string): string {
  validateString(path, "path");
  if (path.length === 0) return ".";
  const hasRoot = path.charCodeAt(0) === SLASH;
  let end = -1;
  let matchedSlash = true;
  for (let index = path.length - 1; index >= 1; --index) {
    if (path.charCodeAt(index) === SLASH) {
      if (!matchedSlash) {
        end = index;
        break;
      }
    } else {
      matchedSlash = false;
    }
  }
  if (end === -1) return hasRoot ? "/" : ".";
  if (hasRoot && end === 1) return "//";
  return path.slice(0, end);
}

/**
 * The last segment of `path`, without `suffix` at its end.
 *
 * @param path The path.
 * @param suffix The text to cut from the end.
 */
export function basename(path: string, suffix?: string): string {
  if (suffix !== undefined) validateString(suffix, "suffix");
  validateString(path, "path");

  let start = 0;
  let end = -1;
  let matchedSlash = true;

  if (suffix !== undefined && suffix.length > 0 && suffix.length <= path.length) {
    if (suffix === path) return "";
    let extIndex = suffix.length - 1;
    let firstNonSlashEnd = -1;
    for (let index = path.length - 1; index >= 0; --index) {
      const code = path.charCodeAt(index);
      if (code === SLASH) {
        if (!matchedSlash) {
          start = index + 1;
          break;
        }
      } else {
        if (firstNonSlashEnd === -1) {
          matchedSlash = false;
          firstNonSlashEnd = index + 1;
        }
        if (extIndex >= 0) {
          if (code === suffix.charCodeAt(extIndex)) {
            if (--extIndex === -1) end = index;
          } else {
            extIndex = -1;
            end = firstNonSlashEnd;
          }
        }
      }
    }
    if (start === end) end = firstNonSlashEnd;
    else if (end === -1) end = path.length;
    return path.slice(start, end);
  }
  for (let index = path.length - 1; index >= 0; --index) {
    if (path.charCodeAt(index) === SLASH) {
      if (!matchedSlash) {
        start = index + 1;
        break;
      }
    } else if (end === -1) {
      matchedSlash = false;
      end = index + 1;
    }
  }
  if (end === -1) return "";
  return path.slice(start, end);
}

/**
 * The extension of the last segment of `path`, with its dot. A name that starts with a dot and has no other dot has no
 * extension.
 *
 * @param path The path.
 */
export function extname(path: string): string {
  validateString(path, "path");
  const base = path.replace(/\/+$/, "").split("/").pop() as string;
  const dot = base.lastIndexOf(".");
  return dot <= 0 || base === ".." ? "" : base.slice(dot);
}

/**
 * The path of the parts of `pathObject`: `dir` or `root`, then `base` or `name` and `ext`.
 *
 * @param pathObject The parts.
 */
export function format(pathObject: FormatInputPathObject): string {
  validateObject(pathObject, "pathObject");
  const dir = pathObject.dir || pathObject.root;
  const ext = pathObject.ext;
  const extension = ext ? `${ext[0] === "." ? "" : "."}${ext}` : "";
  const base = pathObject.base || `${pathObject.name || ""}${extension}`;
  if (!dir) return base;
  return dir === pathObject.root ? `${dir}${base}` : `${dir}/${base}`;
}

/**
 * The parts of `path`: its root, folder, base name, extension, and name.
 *
 * @param path The path.
 */
export function parse(path: string): ParsedPath {
  validateString(path, "path");
  const parsed = { root: "", dir: "", base: "", ext: "", name: "" };
  if (path.length === 0) return parsed;
  const isAbsolute = path.charCodeAt(0) === SLASH;
  let start: number;
  if (isAbsolute) {
    parsed.root = "/";
    start = 1;
  } else {
    start = 0;
  }
  let startDot = -1;
  let startPart = 0;
  let end = -1;
  let matchedSlash = true;
  let index = path.length - 1;
  let preDotState = 0;
  for (; index >= start; --index) {
    const char = path[index];
    if (char === "/") {
      if (!matchedSlash) {
        startPart = index + 1;
        break;
      }
      continue;
    }
    if (end === -1) {
      matchedSlash = false;
      end = index + 1;
    }
    if (char === ".") {
      if (startDot === -1) startDot = index;
      else if (preDotState !== 1) preDotState = 1;
    } else if (startDot !== -1) {
      preDotState = -1;
    }
  }
  if (end !== -1) {
    const first = startPart === 0 && isAbsolute ? 1 : startPart;
    if (
      startDot === -1 ||
      preDotState === 0 ||
      (preDotState === 1 && startDot === end - 1 && startDot === startPart + 1)
    ) {
      parsed.base = parsed.name = path.slice(first, end);
    } else {
      parsed.name = path.slice(first, startDot);
      parsed.base = path.slice(first, end);
      parsed.ext = path.slice(startDot, end);
    }
  }
  if (startPart > 0) parsed.dir = path.slice(0, startPart - 1);
  else if (isAbsolute) parsed.dir = "/";
  return parsed;
}

export const sep = "/" as const;
export const delimiter = ":" as const;

export const posix: PlatformPath = {
  resolve,
  normalize,
  isAbsolute,
  join,
  relative,
  toNamespacedPath,
  dirname,
  basename,
  extname,
  format,
  parse,
  sep,
  delimiter,
} as PlatformPath;

/** The Windows paths, linked with these: `posix.win32 === win32` and `win32.posix === posix`. */
export const win32 = {
  resolve: windows.resolve,
  normalize: windows.normalize,
  isAbsolute: windows.isAbsolute,
  join: windows.join,
  relative: windows.relative,
  toNamespacedPath: windows.toNamespacedPath,
  dirname: windows.dirname,
  basename: windows.basename,
  extname: windows.extname,
  format: windows.format,
  parse: windows.parse,
  sep: "\\",
  delimiter: ";",
} as PlatformPath;
Object.assign(posix, { win32, posix });
Object.assign(win32, { win32, posix });

export default posix;
