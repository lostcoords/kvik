/** The code of `node:timers`: the timer globals and `promises`. Its declaration is `types/timers.d.ts`. */

import type * as Declared from "node:timers";
import promises from "node:timers/promises";

export const { setTimeout, clearTimeout, setImmediate, clearImmediate, setInterval, clearInterval } = globalThis;
export { promises };

const timers: typeof Declared.default = {
  setTimeout,
  clearTimeout,
  setImmediate,
  clearImmediate,
  setInterval,
  clearInterval,
  promises,
};

export default timers;
