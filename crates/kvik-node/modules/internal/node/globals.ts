/**
 * The globals of Node: `Buffer`, hidden from the keys of `globalThis`, `global`, which Node lists there, and the timers
 * with their `Timeout` and `Immediate` handles.
 */

import { define } from "kvik:internal/web/globals";
import "kvik:internal/node/timers";
import { Buffer } from "node:buffer";

define({ Buffer });
Object.defineProperty(globalThis, "global", {
  value: globalThis,
  writable: true,
  enumerable: true,
  configurable: true,
});
