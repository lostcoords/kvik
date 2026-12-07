/** The global `process` of Node: an accessor that a script can replace, and that `Object.keys(globalThis)` does not list. */

import process from "kvik:internal/process/core";

let current: unknown = process;
Object.defineProperty(globalThis, "process", {
  enumerable: false,
  configurable: true,
  get: () => current,
  set: (value: unknown) => {
    current = value;
  },
});
