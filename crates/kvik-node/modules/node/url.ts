/** The code of `node:url`: the conversion of a file path and a `file:` URL. Its declaration is `types/url.d.ts`. */

import { coded, invalidArgType } from "kvik:internal/node/errors";
import { platform } from "kvik:internal/node/native";
import { validateString } from "kvik:internal/node/validators";
import { URL, URLSearchParams } from "kvik:internal/web/url";
import { resolve } from "node:path";

export { URL, URLSearchParams };

/** The ASCII characters that Node writes as `%XX` in the path of a URL: all but letters, digits, and `-._!$&'()*+,/:;=@`. */
const PATH_ESCAPES = /[^A-Za-z0-9\-._!$&'()*+,/:;=@\u0080-\uffff]/g;

/**
 * `value` is a URL: it has a `href` and a `protocol`, and it is no legacy `Url` object.
 *
 * @param value The value to test.
 */
function isUrl(value: unknown): value is URL {
  const candidate = value as { href?: unknown; protocol?: unknown; auth?: unknown; path?: unknown } | null | undefined;
  return Boolean(candidate?.href && candidate.protocol && candidate.auth === undefined && candidate.path === undefined);
}

/**
 * The path of a `file:` URL.
 *
 * @param path A URL or its text.
 */
export function fileURLToPath(path: string | URL): string {
  let url: unknown = path;
  if (typeof path === "string") {
    try {
      url = new URL(path);
    } catch {
      const error = coded(TypeError, "ERR_INVALID_URL", "Invalid URL") as TypeError & { input?: string };
      error.input = path;
      throw error;
    }
  } else if (!isUrl(path)) {
    throw invalidArgType("path", "of type string or an instance of URL", path);
  }
  const file = url as URL;
  if (file.protocol !== "file:") throw coded(TypeError, "ERR_INVALID_URL_SCHEME", "The URL must be of scheme file");
  if (file.hostname !== "") {
    throw coded(TypeError, "ERR_INVALID_FILE_URL_HOST", `File URL host must be "localhost" or empty on ${platform()}`);
  }
  const pathname = file.pathname;
  for (let index = 0; index < pathname.length; index++) {
    if (
      pathname[index] === "%" &&
      pathname[index + 1] === "2" &&
      ((pathname.codePointAt(index + 2) ?? 0) | 0x20) === 0x66
    ) {
      const error = coded(
        TypeError,
        "ERR_INVALID_FILE_URL_PATH",
        "File URL path must not include encoded / characters",
      );
      throw Object.assign(error, { input: file });
    }
  }
  if (!pathname.includes("%")) return pathname;
  try {
    return decodeURIComponent(pathname);
  } catch {
    throw new URIError("URI malformed");
  }
}

/**
 * The `file:` URL of a path. A relative path starts in the working folder, and a trailing slash stays.
 *
 * @param path The path.
 */
export function pathToFileURL(path: string): URL {
  validateString(path, "path");
  let resolved = resolve(path);
  if (path.endsWith("/") && !resolved.endsWith("/")) resolved += "/";
  const escaped = resolved.replace(
    PATH_ESCAPES,
    (character) => `%${character.charCodeAt(0).toString(16).toUpperCase().padStart(2, "0")}`,
  );
  return new URL(`file://${escaped}`);
}

const url = { URL, URLSearchParams, fileURLToPath, pathToFileURL };
export default url;
