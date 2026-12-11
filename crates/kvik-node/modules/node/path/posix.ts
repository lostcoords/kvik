/**
 * The code of `node:path/posix`, which `node:path` re-exports, linked with `win32`.
 */

import { cwd } from "kvik:internal/node/native";
import * as windows from "kvik:internal/node/path_win32";
import { validateString } from "kvik:internal/node/validators";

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
const isSlash = (code: number) => code === SLASH;

/** Resolve path segments from right to left into an absolute POSIX path. */
export function resolve(...paths: string[]): string {
  let resolved = "";
  for (let index = paths.length - 1; index >= 0 && resolved.charCodeAt(0) !== SLASH; index--) {
    const segment = paths[index];
    validateString(segment, `paths[${index}]`);
    if (segment.length > 0) resolved = `${segment}/${resolved}`;
  }
  if (resolved.charCodeAt(0) !== SLASH) resolved = `${cwd()}/${resolved}`;
  return `/${windows.normalizeString(resolved, false, "/", "/")}`;
}

/** Normalize `.`, `..`, and repeated slashes in a POSIX path. */
export function normalize(path: string): string {
  validateString(path, "path");
  if (path.length === 0) return ".";
  const absolute = path.charCodeAt(0) === SLASH;
  const trailing = path.charCodeAt(path.length - 1) === SLASH;
  let normalized = windows.normalizeString(path, !absolute, "/", "/");
  if (normalized.length === 0) return absolute ? "/" : trailing ? "./" : ".";
  if (trailing) normalized += "/";
  return absolute ? `/${normalized}` : normalized;
}

/** Whether `path` starts with `/`. */
export function isAbsolute(path: string): boolean {
  validateString(path, "path");
  return path.length > 0 && path.charCodeAt(0) === SLASH;
}

/** Join and normalize POSIX path segments. */
export function join(...paths: string[]): string {
  if (paths.length === 0) return ".";
  const segments: string[] = [];
  for (const segment of paths) {
    validateString(segment, "path");
    if (segment.length > 0) segments.push(segment);
  }
  return segments.length === 0 ? "." : normalize(segments.join("/"));
}

/** Compute the relative POSIX path from `from` to `to`. */
export function relative(from: string, to: string): string {
  validateString(from, "from");
  validateString(to, "to");
  const source = resolve(from).split("/").filter(Boolean);
  const target = resolve(to).split("/").filter(Boolean);
  let common = 0;
  while (common < Math.min(source.length, target.length) && source[common] === target[common]) common++;
  return [...source.slice(common).map(() => ".."), ...target.slice(common)].join("/");
}

/** Return `path` unchanged on POSIX. */
export function toNamespacedPath(path: string): string {
  return path;
}

/** Return the directory name of a POSIX path. */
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

/** Return the last segment of `path`, stripping `suffix` if matched. */
export function basename(path: string, suffix?: string): string {
  return windows.basenameCore(path, suffix, 0, isSlash);
}

/** Return the extension of the last segment of `path`, including its dot. */
export function extname(path: string): string {
  validateString(path, "path");
  const base = path.replace(/\/+$/, "").split("/").pop() as string;
  const dot = base.lastIndexOf(".");
  return dot <= 0 || base === ".." ? "" : base.slice(dot);
}

/** Format a path object into a POSIX path string. */
export function format(pathObject: FormatInputPathObject): string {
  return windows.formatCore(pathObject, "/");
}

/** Parse a POSIX path into `{ root, dir, base, ext, name }`. */
export function parse(path: string): ParsedPath {
  validateString(path, "path");
  const parsed = { root: "", dir: "", base: "", ext: "", name: "" };
  if (path.length === 0) return parsed;
  const absolute = path.charCodeAt(0) === SLASH;
  const start = absolute ? 1 : 0;
  if (absolute) parsed.root = "/";
  const { startPart, end, startDot } = windows.lastPart(path, start, isSlash, 0);
  if (end !== -1) {
    const first = startPart === 0 && absolute ? 1 : startPart;
    if (startDot === -1) parsed.base = parsed.name = path.slice(first, end);
    else {
      parsed.name = path.slice(first, startDot);
      parsed.base = path.slice(first, end);
      parsed.ext = path.slice(startDot, end);
    }
  }
  if (startPart > 0) parsed.dir = path.slice(0, startPart - 1);
  else if (absolute) parsed.dir = "/";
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
