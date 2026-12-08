/**
 * The paths of Node: POSIX paths, and Windows paths in `win32`. Each function works on the text: it reads no file.
 * `resolve` and `relative` start in the working folder of the process. Each argument that is no string throws a
 * `TypeError` with the code `ERR_INVALID_ARG_TYPE`. There is no `matchesGlob`. `node:path` is `node:path/posix`, and
 * each module has its bare name: `path`, `path/posix`, and `path/win32`.
 */
declare module "node:path/posix" {
  /** The parts of a path that `format` takes. */
  export interface FormatInputPathObject {
    /** The root, such as `/`. */
    root?: string;
    /** The folder. It wins over `root`. */
    dir?: string;
    /** The file name with its extension. It wins over `name` and `ext`. */
    base?: string;
    /** The file name without its extension. */
    name?: string;
    /** The extension. A missing dot is added. */
    ext?: string;
  }

  /** The parts of a path that `parse` gives. */
  export interface ParsedPath {
    readonly root: string;
    readonly dir: string;
    readonly base: string;
    readonly ext: string;
    readonly name: string;
  }

  /** The functions on paths. */
  export interface PlatformPath {
    /** The absolute path of `paths` from the right to the first absolute one, then the working folder. */
    resolve: (...paths: string[]) => string;
    /** `path` without `.`, `..`, and repeated slashes. A trailing slash stays. */
    normalize: (path: string) => string;
    /** `path` starts with a slash. */
    isAbsolute: (path: string) => boolean;
    /** The normalized path of `paths` joined with slashes. An empty result is `.`. */
    join: (...paths: string[]) => string;
    /** The relative path from `from` to `to`, both resolved first. */
    relative: (from: string, to: string) => string;
    /** `path`: POSIX has no namespaces. */
    toNamespacedPath: (path: string) => string;
    /** The folder of `path`. */
    dirname: (path: string) => string;
    /** The last segment of `path`, without `suffix` at its end. */
    basename: (path: string, suffix?: string) => string;
    /** The extension of the last segment of `path`, with its dot, or an empty string. */
    extname: (path: string) => string;
    /** The path of the parts of `pathObject`. */
    format: (pathObject: FormatInputPathObject) => string;
    /** The parts of `path`. */
    parse: (path: string) => ParsedPath;
    /** The separator of segments: `/`, or `\\` in `win32`. */
    readonly sep: "/" | "\\";
    /** The separator of the paths in a list, such as `PATH`: `:`, or `;` in `win32`. */
    readonly delimiter: ":" | ";";
    /** The POSIX paths. */
    readonly posix: PlatformPath;
    /** The Windows paths: drive letters, UNC roots, and both slashes as separators. */
    readonly win32: PlatformPath;
  }

  export const resolve: PlatformPath["resolve"];
  export const normalize: PlatformPath["normalize"];
  export const isAbsolute: PlatformPath["isAbsolute"];
  export const join: PlatformPath["join"];
  export const relative: PlatformPath["relative"];
  export const toNamespacedPath: PlatformPath["toNamespacedPath"];
  export const dirname: PlatformPath["dirname"];
  export const basename: PlatformPath["basename"];
  export const extname: PlatformPath["extname"];
  export const format: PlatformPath["format"];
  export const parse: PlatformPath["parse"];
  export const sep: "/";
  export const delimiter: ":";
  export const posix: PlatformPath;
  export const win32: PlatformPath;

  const path: PlatformPath;
  export default path;
}

declare module "node:path/win32" {
  import type { PlatformPath } from "node:path/posix";

  export const resolve: PlatformPath["resolve"];
  export const normalize: PlatformPath["normalize"];
  export const isAbsolute: PlatformPath["isAbsolute"];
  export const join: PlatformPath["join"];
  export const relative: PlatformPath["relative"];
  export const toNamespacedPath: PlatformPath["toNamespacedPath"];
  export const dirname: PlatformPath["dirname"];
  export const basename: PlatformPath["basename"];
  export const extname: PlatformPath["extname"];
  export const format: PlatformPath["format"];
  export const parse: PlatformPath["parse"];
  export const sep: "\\";
  export const delimiter: ";";
  export const posix: PlatformPath;
  export const win32: PlatformPath;

  const path: PlatformPath;
  export default path;
}

declare module "node:path" {
  export * from "node:path/posix";
  export { default } from "node:path/posix";
}
