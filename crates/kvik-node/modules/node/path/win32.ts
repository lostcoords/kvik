/** The code of `node:path/win32`: `path.win32`. Its declaration is `types/path.d.ts`. */

import { win32 } from "node:path/posix";

export const {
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
  posix,
} = win32;
export const sep = "\\";
export const delimiter = ";";
export { win32 };
export default win32;
