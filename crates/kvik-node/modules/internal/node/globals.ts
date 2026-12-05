/** The globals of Node: `Buffer`, hidden from the keys of `globalThis`, and `global`, which Node lists there. */

import { define } from "kvik:internal/web/globals";
import { Buffer } from "node:buffer";

define({ Buffer });
Object.defineProperty(globalThis, "global", {
  value: globalThis,
  writable: true,
  enumerable: true,
  configurable: true,
});
