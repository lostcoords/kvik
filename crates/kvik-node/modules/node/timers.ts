/** The code of `node:timers`: the timer globals and `promises`. */

import promises from "node:timers/promises";

export const { setTimeout, clearTimeout, setImmediate, clearImmediate, setInterval, clearInterval } = globalThis;
export { promises };

const timers = {
  setTimeout,
  clearTimeout,
  setImmediate,
  clearImmediate,
  setInterval,
  clearInterval,
  promises,
};

export default timers;
