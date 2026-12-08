/**
 * The globals of Node: `Buffer`, hidden from the keys of `globalThis` and loaded at its first use, `global`, which
 * Node lists there, and the timers with their `Timeout` and `Immediate` handles.
 */

import { lazy } from "kvik:internal/web/globals";
import "kvik:internal/node/timers";

lazy("node:buffer", ["Buffer"]);
Object.defineProperty(globalThis, "global", {
  value: globalThis,
  writable: true,
  enumerable: true,
  configurable: true,
});
