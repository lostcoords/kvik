/**
 * Windows path operations (`path.win32`) plus shared path helpers used by `node:path/posix`.
 */

import { cwd } from "kvik:internal/node/native";
import { validateObject, validateString } from "kvik:internal/node/validators";
import type { FormatInputPathObject, ParsedPath } from "node:path/posix";

const SLASH = 0x2f;
const BACKSLASH = 0x5c;
const DOT = 0x2e;
const COLON = 0x3a;

const RESERVED = new Set([
  "CON",
  "PRN",
  "AUX",
  "NUL",
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9, "\xb9", "\xb2", "\xb3"].flatMap((n) => [`COM${n}`, `LPT${n}`]),
]);

const isSeparator = (code: number) => code === SLASH || code === BACKSLASH;
const isDeviceRoot = (code: number) => (code >= 0x41 && code <= 0x5a) || (code >= 0x61 && code <= 0x7a);
const isReserved = (path: string, colon: number) => RESERVED.has(path.slice(0, colon).toUpperCase());
const hasDrive = (path: string) => isDeviceRoot(path.charCodeAt(0)) && path.charCodeAt(1) === COLON;

/** Resolve `.` and `..` segments and collapse separators into `sep`. */
export function normalizeString(path: string, allowAboveRoot: boolean, split: string | RegExp, sep: string): string {
  const stack: string[] = [];
  for (const segment of path.split(split)) {
    if (segment === "" || segment === ".") continue;
    if (segment !== "..") stack.push(segment);
    else if (stack.length > 0 && stack[stack.length - 1] !== "..") stack.pop();
    else if (allowAboveRoot) stack.push("..");
  }
  return stack.join(sep);
}

/** Shared `basename` core for POSIX and Windows paths. */
export function basenameCore(
  path: string,
  suffix: string | undefined,
  start: number,
  isSep: (code: number) => boolean,
): string {
  if (suffix !== undefined) validateString(suffix, "suffix");
  validateString(path, "path");
  let end = path.length;
  while (end > start && isSep(path.charCodeAt(end - 1))) end--;
  if (end === start) {
    if (suffix !== undefined && suffix.length > 0 && suffix.length <= path.length) {
      return suffix === path ? "" : path.slice(start);
    }
    return "";
  }
  let head = end;
  while (head > start && !isSep(path.charCodeAt(head - 1))) head--;
  const base = path.slice(head, end);
  if (suffix !== undefined && suffix.length > 0) {
    if (suffix === path) return "";
    if (base.endsWith(suffix) && base.length > suffix.length) return base.slice(0, -suffix.length);
  }
  return base;
}

/** Shared last-segment scanner for `parse` and `extname`. */
export function lastPart(
  path: string,
  rootEnd: number,
  isSep: (code: number) => boolean,
  initialStartPart = rootEnd,
): { startPart: number; end: number; startDot: number } {
  let startDot = -1;
  let startPart = initialStartPart;
  let end = -1;
  let matchedSlash = true;
  let preDotState = 0;
  for (let i = path.length - 1; i >= rootEnd; --i) {
    const code = path.charCodeAt(i);
    if (isSep(code)) {
      if (!matchedSlash) {
        startPart = i + 1;
        break;
      }
      continue;
    }
    if (end === -1) {
      matchedSlash = false;
      end = i + 1;
    }
    if (code === DOT) {
      if (startDot === -1) startDot = i;
      else if (preDotState !== 1) preDotState = 1;
    } else if (startDot !== -1) {
      preDotState = -1;
    }
  }
  const noExtension =
    startDot === -1 || preDotState === 0 || (preDotState === 1 && startDot === end - 1 && startDot === startPart + 1);
  return { startPart, end, startDot: noExtension ? -1 : startDot };
}

/** Shared `format` implementation for POSIX and Windows paths. */
export function formatCore(pathObject: FormatInputPathObject, sep: string): string {
  validateObject(pathObject, "pathObject");
  const dir = pathObject.dir || pathObject.root;
  const ext = pathObject.ext ? `${pathObject.ext[0] === "." ? "" : "."}${pathObject.ext}` : "";
  const base = pathObject.base || `${pathObject.name || ""}${ext}`;
  if (!dir) return base;
  return dir === pathObject.root ? `${dir}${base}` : `${dir}${sep}${base}`;
}

function uncRoot(path: string): { server: string; end: number; share: number } | undefined {
  let j = 2;
  let last = j;
  while (j < path.length && !isSeparator(path.charCodeAt(j))) j++;
  if (j >= path.length || j === last) return undefined;
  const server = path.slice(last, j);
  last = j;
  while (j < path.length && isSeparator(path.charCodeAt(j))) j++;
  if (j >= path.length || j === last) return undefined;
  last = j;
  while (j < path.length && !isSeparator(path.charCodeAt(j))) j++;
  if (j !== path.length && j === last) return undefined;
  return { server, end: j, share: last };
}

export function resolve(...paths: string[]): string {
  let resolvedDevice = "";
  let resolvedTail = "";
  let resolvedAbsolute = false;
  for (let i = paths.length - 1; i >= -1; i--) {
    let path: string;
    if (i >= 0) {
      path = paths[i] as string;
      validateString(path, `paths[${i}]`);
      if (path.length === 0) continue;
    } else if (resolvedDevice.length === 0) {
      path = cwd();
      if (paths.length === 0 || (paths.length === 1 && (paths[0] === "" || paths[0] === "."))) {
        return path.replaceAll("/", "\\");
      }
    } else {
      path = cwd();
      if (path.slice(0, 2).toLowerCase() !== resolvedDevice.toLowerCase() && path.charCodeAt(2) === BACKSLASH) {
        path = `${resolvedDevice}\\`;
      }
    }
    const len = path.length;
    let rootEnd = 0;
    let device = "";
    let isAbsolute = false;
    const code = path.charCodeAt(0);
    if (len === 1) {
      if (isSeparator(code)) {
        rootEnd = 1;
        isAbsolute = true;
      }
    } else if (isSeparator(code)) {
      isAbsolute = true;
      rootEnd = 1;
      if (isSeparator(path.charCodeAt(1))) {
        rootEnd = 0;
        const unc = uncRoot(path);
        if (unc !== undefined) {
          if (unc.server !== "." && unc.server !== "?") {
            device = `\\\\${unc.server}\\${path.slice(unc.share, unc.end)}`;
            rootEnd = unc.end;
          } else {
            device = `\\\\${unc.server}`;
            rootEnd = 4;
          }
        }
      }
    } else if (hasDrive(path)) {
      device = path.slice(0, 2);
      rootEnd = 2;
      if (len > 2 && isSeparator(path.charCodeAt(2))) {
        isAbsolute = true;
        rootEnd = 3;
      }
    }
    if (device.length > 0) {
      if (resolvedDevice.length > 0) {
        if (device.toLowerCase() !== resolvedDevice.toLowerCase()) continue;
      } else {
        resolvedDevice = device;
      }
    }
    if (resolvedAbsolute) {
      if (resolvedDevice.length > 0) break;
    } else {
      resolvedTail = `${path.slice(rootEnd)}\\${resolvedTail}`;
      resolvedAbsolute = isAbsolute;
      if (isAbsolute && resolvedDevice.length > 0) break;
    }
  }
  resolvedTail = normalizeString(resolvedTail, !resolvedAbsolute, /[\\/]/, "\\");
  return resolvedAbsolute ? `${resolvedDevice}\\${resolvedTail}` : `${resolvedDevice}${resolvedTail}` || ".";
}

export function normalize(path: string): string {
  validateString(path, "path");
  const len = path.length;
  if (len === 0) return ".";
  let rootEnd = 0;
  let device: string | undefined;
  let isAbsolute = false;
  const code = path.charCodeAt(0);
  if (len === 1) return code === SLASH ? "\\" : path;
  if (isSeparator(code)) {
    isAbsolute = true;
    rootEnd = 1;
    if (isSeparator(path.charCodeAt(1))) {
      rootEnd = 0;
      const unc = uncRoot(path);
      if (unc !== undefined) {
        if (unc.server === "." || unc.server === "?") {
          device = `\\\\${unc.server}`;
          rootEnd = 4;
          const possible = path.slice(4, path.indexOf(":") + 1);
          if (isReserved(possible, possible.length - 1)) {
            device = `\\\\?\\${possible}`;
            rootEnd = 4 + possible.length;
          }
        } else if (unc.end === len) {
          return `\\\\${unc.server}\\${path.slice(unc.share)}\\`;
        } else {
          device = `\\\\${unc.server}\\${path.slice(unc.share, unc.end)}`;
          rootEnd = unc.end;
        }
      }
    }
  } else {
    const colon = path.indexOf(":");
    if (colon > 0) {
      if (isDeviceRoot(code) && colon === 1) {
        device = path.slice(0, 2);
        rootEnd = 2;
        if (len > 2 && isSeparator(path.charCodeAt(2))) {
          isAbsolute = true;
          rootEnd = 3;
        }
      } else if (isReserved(path, colon)) {
        device = path.slice(0, colon + 1);
        rootEnd = colon + 1;
      }
    }
  }
  let tail = rootEnd < len ? normalizeString(path.slice(rootEnd), !isAbsolute, /[\\/]/, "\\") : "";
  if (tail.length === 0 && !isAbsolute) tail = ".";
  if (tail.length > 0 && isSeparator(path.charCodeAt(len - 1))) tail += "\\";
  if (!isAbsolute && device === undefined && path.includes(":")) {
    if (tail.length >= 2 && hasDrive(tail)) return `.\\${tail}`;
    let index = path.indexOf(":");
    do {
      if (index === len - 1 || isSeparator(path.charCodeAt(index + 1))) return `.\\${tail}`;
      index = path.indexOf(":", index + 1);
    } while (index !== -1);
  }
  if (isReserved(path, path.indexOf(":"))) return `.\\${device ?? ""}${tail}`;
  if (device === undefined) return isAbsolute ? `\\${tail}` : tail;
  return isAbsolute ? `${device}\\${tail}` : `${device}${tail}`;
}

export function isAbsolute(path: string): boolean {
  validateString(path, "path");
  return isSeparator(path.charCodeAt(0)) || (path.length > 2 && hasDrive(path) && isSeparator(path.charCodeAt(2)));
}

export function join(...paths: string[]): string {
  if (paths.length === 0) return ".";
  const parts: string[] = [];
  for (const segment of paths) {
    validateString(segment, "path");
    if (segment.length > 0) parts.push(segment);
  }
  if (parts.length === 0) return ".";
  const first = parts[0] as string;
  let joined = parts.join("\\");
  let needsReplace = true;
  let slashCount = 0;
  if (isSeparator(first.charCodeAt(0))) {
    ++slashCount;
    if (first.length > 1 && isSeparator(first.charCodeAt(1))) {
      ++slashCount;
      if (first.length > 2) {
        if (isSeparator(first.charCodeAt(2))) ++slashCount;
        else needsReplace = false;
      }
    }
  }
  if (needsReplace) {
    while (slashCount < joined.length && isSeparator(joined.charCodeAt(slashCount))) slashCount++;
    if (slashCount >= 2) joined = `\\${joined.slice(slashCount)}`;
  }
  const reserved = joined
    .split("\\")
    .filter(Boolean)
    .some((part) => {
      const colon = part.indexOf(":");
      return colon !== -1 && isReserved(part, colon);
    });
  return reserved ? joined.replaceAll("/", "\\") : normalize(joined);
}

export function relative(from: string, to: string): string {
  validateString(from, "from");
  validateString(to, "to");
  if (from === to) return "";
  const fromOrig = resolve(from);
  const toOrig = resolve(to);
  if (fromOrig === toOrig || fromOrig.toLowerCase() === toOrig.toLowerCase()) return "";
  const fromSplit = fromOrig.split("\\");
  const toSplit = toOrig.split("\\");
  if (fromSplit[fromSplit.length - 1] === "") fromSplit.pop();
  if (toSplit[toSplit.length - 1] === "") toSplit.pop();
  const minCommon = fromOrig.startsWith("\\\\") || toOrig.startsWith("\\\\") ? 3 : 1;
  const length = Math.min(fromSplit.length, toSplit.length);
  let i = 0;
  while (i < length && (fromSplit[i] as string).toLowerCase() === (toSplit[i] as string).toLowerCase()) i++;
  if (i < minCommon) return toOrig;
  if (i === length) {
    if (toSplit.length > length) return toSplit.slice(i).join("\\");
    if (fromSplit.length > length) return `${"..\\".repeat(fromSplit.length - 1 - i)}..`;
    return "";
  }
  return "..\\".repeat(fromSplit.length - i) + toSplit.slice(i).join("\\");
}

export function toNamespacedPath(path: string): string {
  if (typeof path !== "string" || path.length === 0) return path;
  const resolved = resolve(path);
  if (resolved.length <= 2) return path;
  if (resolved.charCodeAt(0) === BACKSLASH) {
    if (resolved.charCodeAt(1) === BACKSLASH) {
      const code = resolved.charCodeAt(2);
      if (code !== 0x3f && code !== DOT) return `\\\\?\\UNC\\${resolved.slice(2)}`;
    }
  } else if (hasDrive(resolved) && resolved.charCodeAt(2) === BACKSLASH) {
    return `\\\\?\\${resolved}`;
  }
  return resolved;
}

function rootOf(path: string): { rootEnd: number; offset: number; whole: boolean } {
  const code = path.charCodeAt(0);
  if (isSeparator(code)) {
    if (isSeparator(path.charCodeAt(1))) {
      const unc = uncRoot(path);
      if (unc !== undefined) {
        if (unc.end === path.length) return { rootEnd: unc.end, offset: unc.end, whole: true };
        return { rootEnd: unc.end + 1, offset: unc.end + 1, whole: false };
      }
    }
    return { rootEnd: 1, offset: 1, whole: false };
  }
  if (hasDrive(path)) {
    const end = path.length > 2 && isSeparator(path.charCodeAt(2)) ? 3 : 2;
    return { rootEnd: end, offset: end, whole: false };
  }
  return { rootEnd: -1, offset: 0, whole: false };
}

export function dirname(path: string): string {
  validateString(path, "path");
  const len = path.length;
  if (len === 0) return ".";
  if (len === 1) return isSeparator(path.charCodeAt(0)) ? path : ".";
  const { rootEnd, offset, whole } = rootOf(path);
  if (whole) return path;
  let end = -1;
  let matchedSlash = true;
  for (let i = len - 1; i >= offset; --i) {
    if (isSeparator(path.charCodeAt(i))) {
      if (!matchedSlash) {
        end = i;
        break;
      }
    } else {
      matchedSlash = false;
    }
  }
  if (end === -1) return rootEnd === -1 ? "." : path.slice(0, rootEnd);
  return path.slice(0, end);
}

export function basename(path: string, suffix?: string): string {
  return basenameCore(
    path,
    suffix,
    typeof path === "string" && path.length >= 2 && hasDrive(path) ? 2 : 0,
    isSeparator,
  );
}

export function extname(path: string): string {
  validateString(path, "path");
  const { end, startDot } = lastPart(path, path.length >= 2 && hasDrive(path) ? 2 : 0, isSeparator);
  return startDot === -1 || end === -1 ? "" : path.slice(startDot, end);
}

export function format(pathObject: FormatInputPathObject): string {
  return formatCore(pathObject, "\\");
}

export function parse(path: string): ParsedPath {
  validateString(path, "path");
  const parsed = { root: "", dir: "", base: "", ext: "", name: "" };
  const len = path.length;
  if (len === 0) return parsed;
  if (len === 1) {
    if (isSeparator(path.charCodeAt(0))) parsed.root = parsed.dir = path;
    else parsed.base = parsed.name = path;
    return parsed;
  }
  let rootEnd = 0;
  if (isSeparator(path.charCodeAt(0))) {
    rootEnd = rootOf(path).rootEnd;
  } else if (hasDrive(path)) {
    if (len <= 2 || (len === 3 && isSeparator(path.charCodeAt(2)))) {
      parsed.root = parsed.dir = path;
      return parsed;
    }
    rootEnd = isSeparator(path.charCodeAt(2)) ? 3 : 2;
  }
  if (rootEnd > 0) parsed.root = path.slice(0, rootEnd);
  const { startPart, end, startDot } = lastPart(path, rootEnd, isSeparator);
  if (end !== -1) {
    if (startDot === -1) parsed.base = parsed.name = path.slice(startPart, end);
    else {
      parsed.name = path.slice(startPart, startDot);
      parsed.base = path.slice(startPart, end);
      parsed.ext = path.slice(startDot, end);
    }
  }
  parsed.dir = startPart > 0 && startPart !== rootEnd ? path.slice(0, startPart - 1) : parsed.root;
  return parsed;
}
