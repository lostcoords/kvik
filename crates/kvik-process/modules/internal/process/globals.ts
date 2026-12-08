/**
 * The global `process` of Node: an accessor that a script can replace, and that `Object.keys(globalThis)` does not
 * list. As in Node, `kvik:internal/process/core` loads at the first use of `process`, or at the first fault, which the
 * host gives to its `fault`, so a program that uses neither does not pay for it.
 */

import { importSync } from "kvik:internal/native";
import type * as Core from "kvik:internal/process/core";

const core = () => importSync<typeof Core>("kvik:internal/process/core");

let replaced: { value: unknown } | undefined;
Object.defineProperty(globalThis, "process", {
  enumerable: false,
  configurable: true,
  get: () => (replaced === undefined ? core().default : replaced.value),
  set: (value: unknown) => {
    replaced = { value };
  },
});
