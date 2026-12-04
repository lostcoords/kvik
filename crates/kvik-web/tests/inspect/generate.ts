/**
 * Write `expected.json`: what `Deno.inspect` gives for each value of `cases.ts`, with the default options and with the
 * options of `@std/assert`. Run it with `deno run --allow-write generate.ts` in this folder after a change of the cases.
 */

import { cases } from "./cases.ts";

const std = {
  depth: Number.POSITIVE_INFINITY,
  sorted: true,
  trailingComma: true,
  compact: false,
  iterableLimit: Number.POSITIVE_INFINITY,
  getters: true,
  strAbbreviateSize: Number.POSITIVE_INFINITY,
};
const expected = cases.map((entry) => {
  const value = entry[1]();
  return { name: entry[0], default: Deno.inspect(value), std: Deno.inspect(value, std) };
});
await Deno.writeTextFile(new URL("./expected.json", import.meta.url), `${JSON.stringify(expected, null, 2)}\n`);
