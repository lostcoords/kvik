/**
 * The conversion of a file path and a `file:` URL, as `node:url` of Node does it on POSIX, and the classes `URL` and
 * `URLSearchParams`. The legacy `parse`, `format`, and `resolve` are not here.
 * - A text that is no URL throws a `TypeError` with the code `ERR_INVALID_URL`.
 * - `fileURLToPath` throws a `TypeError` for a URL that is not `file:` (`ERR_INVALID_URL_SCHEME`), has a host that is
 *   not `localhost` (`ERR_INVALID_FILE_URL_HOST`), or has an encoded `/` in its path (`ERR_INVALID_FILE_URL_PATH`).
 */
declare module "node:url" {
  /** The path of a `file:` URL, with its percent encoding decoded. */
  export function fileURLToPath(path: string | URL): string;

  /**
   * The `file:` URL of `path`, which a relative path starts in the working folder. A trailing slash stays. The path
   * has its `%`, `\`, tab, newline, return, `#`, `?`, `[`, `]`, `|`, and `~` percent encoded.
   */
  export function pathToFileURL(path: string): URL;

  /** The global `URL`. */
  export const URL: typeof import("kvik:internal/web/url").URL;
  /** The global `URLSearchParams`. */
  export const URLSearchParams: typeof import("kvik:internal/web/url").URLSearchParams;

  const url: {
    readonly URL: typeof URL;
    readonly URLSearchParams: typeof URLSearchParams;
    readonly fileURLToPath: typeof fileURLToPath;
    readonly pathToFileURL: typeof pathToFileURL;
  };
  export default url;
}
