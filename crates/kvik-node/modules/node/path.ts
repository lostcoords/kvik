/** The code of `node:path`: the POSIX paths of Node. Its declaration is `types/path.d.ts`. */

import { cwd } from "kvik:internal/node/native";
import { validateObject, validateString } from "kvik:internal/node/validators";
import type { FormatInputPathObject, ParsedPath, PlatformPath } from "node:path";

const SLASH = 0x2f;
const DOT = 0x2e;

/**
 * `path` with each `.` and `..` segment resolved and each run of slashes made one. A path above the root keeps its
 * `..` segments only with `allowAboveRoot`.
 *
 * @param path The path.
 * @param allowAboveRoot Keep the `..` segments that leave the start of a relative path.
 */
function normalizeString(path: string, allowAboveRoot: boolean): string {
  let result = "";
  let lastSegmentLength = 0;
  let lastSlash = -1;
  let dots = 0;
  let code = 0;
  for (let index = 0; index <= path.length; ++index) {
    if (index < path.length) code = path.charCodeAt(index);
    else if (code === SLASH) break;
    else code = SLASH;

    if (code === SLASH) {
      const repeatedSlashOrDot = lastSlash === index - 1 || dots === 1;
      if (repeatedSlashOrDot) {
        lastSlash = index;
        dots = 0;
        continue;
      }
      if (dots === 2) {
        if (
          result.length < 2 ||
          lastSegmentLength !== 2 ||
          result.charCodeAt(result.length - 1) !== DOT ||
          result.charCodeAt(result.length - 2) !== DOT
        ) {
          if (result.length > 2) {
            const lastSlashIndex = result.length - lastSegmentLength - 1;
            if (lastSlashIndex === -1) {
              result = "";
              lastSegmentLength = 0;
            } else {
              result = result.slice(0, lastSlashIndex);
              lastSegmentLength = result.length - 1 - result.lastIndexOf("/");
            }
            lastSlash = index;
            dots = 0;
            continue;
          } else if (result.length !== 0) {
            result = "";
            lastSegmentLength = 0;
            lastSlash = index;
            dots = 0;
            continue;
          }
        }
        if (allowAboveRoot) {
          result += result.length > 0 ? "/.." : "..";
          lastSegmentLength = 2;
        }
      } else {
        if (result.length > 0) result += `/${path.slice(lastSlash + 1, index)}`;
        else result = path.slice(lastSlash + 1, index);
        lastSegmentLength = index - lastSlash - 1;
      }
      lastSlash = index;
      dots = 0;
    } else if (code === DOT && dots !== -1) {
      ++dots;
    } else {
      dots = -1;
    }
  }
  return result;
}

/**
 * The absolute path of the segments, from the right to the first absolute one, then the working folder.
 *
 * @param paths The segments.
 */
export function resolve(...paths: string[]): string {
  if (paths.length === 0 || (paths.length === 1 && (paths[0] === "" || paths[0] === "."))) {
    const folder = cwd();
    if (folder.charCodeAt(0) === SLASH) return folder;
  }
  let resolvedPath = "";
  let resolvedAbsolute = false;
  for (let index = paths.length - 1; index >= 0 && !resolvedAbsolute; index--) {
    const segment = paths[index];
    validateString(segment, `paths[${index}]`);
    if (segment.length === 0) continue;
    resolvedPath = `${segment}/${resolvedPath}`;
    resolvedAbsolute = segment.charCodeAt(0) === SLASH;
  }
  if (!resolvedAbsolute) {
    const folder = cwd();
    resolvedPath = `${folder}/${resolvedPath}`;
    resolvedAbsolute = folder.charCodeAt(0) === SLASH;
  }
  resolvedPath = normalizeString(resolvedPath, !resolvedAbsolute);
  if (resolvedAbsolute) return `/${resolvedPath}`;
  return resolvedPath.length > 0 ? resolvedPath : ".";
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
  if (from === to) return "";
  const source = resolve(from);
  const target = resolve(to);
  if (source === target) return "";

  const fromStart = 1;
  const fromEnd = source.length;
  const fromLength = fromEnd - fromStart;
  const toStart = 1;
  const toLength = target.length - toStart;

  const length = fromLength < toLength ? fromLength : toLength;
  let lastCommonSep = -1;
  let index = 0;
  for (; index < length; index++) {
    const fromCode = source.charCodeAt(fromStart + index);
    if (fromCode !== target.charCodeAt(toStart + index)) break;
    else if (fromCode === SLASH) lastCommonSep = index;
  }
  if (index === length) {
    if (toLength > length) {
      if (target.charCodeAt(toStart + index) === SLASH) return target.slice(toStart + index + 1);
      if (index === 0) return target.slice(toStart + index);
    } else if (fromLength > length) {
      if (source.charCodeAt(fromStart + index) === SLASH) lastCommonSep = index;
      else if (index === 0) lastCommonSep = 0;
    }
  }

  let out = "";
  for (index = fromStart + lastCommonSep + 1; index <= fromEnd; ++index) {
    if (index === fromEnd || source.charCodeAt(index) === SLASH) out += out.length === 0 ? ".." : "/..";
  }
  return `${out}${target.slice(toStart + lastCommonSep)}`;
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
  let startDot = -1;
  let startPart = 0;
  let end = -1;
  let matchedSlash = true;
  let preDotState: 0 | 1 | -1 = 0;
  for (let index = path.length - 1; index >= 0; --index) {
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
  if (
    startDot === -1 ||
    end === -1 ||
    preDotState === 0 ||
    (preDotState === 1 && startDot === end - 1 && startDot === startPart + 1)
  ) {
    return "";
  }
  return path.slice(startDot, end);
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

export const posix = {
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
  posix: undefined as unknown as PlatformPath,
};
posix.posix = posix;

export default posix;
