/**
 * Write `expected.json`: the outcome of each case of `cases.ts` with `@std/assert` 1.0.19 on Deno, without colors, with
 * the values written by `util.inspect` of Node, as `kvik:assert` writes them. Run it with
 * `NO_COLOR=1 deno run --allow-write generate.ts` in this folder after a change of the cases.
 */

import { inspect } from "node:util";

/** The options of `Deno.inspect`, which `@std/assert` passes. */
interface DenoOptions {
  depth?: number;
  sorted?: boolean;
  compact?: number | boolean;
  iterableLimit?: number;
  getters?: boolean;
  strAbbreviateSize?: number;
}

Object.defineProperty(globalThis, "Deno", {
  value: {
    ...Deno,
    inspect: (value: unknown, options: DenoOptions = {}) =>
      inspect(value, {
        depth: options.depth,
        sorted: options.sorted,
        compact: options.compact,
        maxArrayLength: options.iterableLimit,
        getters: options.getters,
        maxStringLength: options.strAbbreviateSize,
      }),
  },
});

const std = await import("jsr:@std/assert@1.0.19");
const { outcomes } = await import("./cases.ts");
// External: `util.inspect` of Deno 2.9 shows the byte length of an `ArrayBuffer` as `byteLength`, and the one of Node 26
// as `[byteLength]`.
const expected = (await outcomes(std)).map((entry) => ({
  ...entry,
  outcome: entry.outcome.replace(/^(\s+)byteLength: /gm, "$1[byteLength]: "),
}));
await Deno.writeTextFile(new URL("./expected.json", import.meta.url), `${JSON.stringify(expected, null, 2)}\n`);
