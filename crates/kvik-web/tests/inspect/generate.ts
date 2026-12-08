/**
 * Write `expected.json`: what `util.inspect` of Node 26 gives for each value of `cases.ts`, with the default options and
 * with the options of a full report (every level and item, keys sorted, getters read). Run it with `node generate.ts` in this folder after a change of the cases.
 */
import { writeFileSync } from "node:fs";
import { inspect } from "node:util";
import { cases } from "./cases.ts";

if (process.versions.node.split(".")[0] !== "26") {
  console.error(`The expected texts are those of Node 26, and this is Node ${process.versions.node}.`);
  process.exit(1);
}

const assert = {
  depth: Number.POSITIVE_INFINITY,
  sorted: true,
  compact: false,
  maxArrayLength: Number.POSITIVE_INFINITY,
  getters: true,
  maxStringLength: Number.POSITIVE_INFINITY,
} as const;
const expected = cases.map((entry) => {
  const value = entry[1]();
  return { name: entry[0], default: inspect(value), assert: inspect(value, assert) };
});
writeFileSync(new URL("./expected.json", import.meta.url), `${JSON.stringify(expected, null, 2)}\n`);
