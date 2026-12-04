/**
 * Write `expected.json`: the outcome of each case of `cases.ts` with `@std/assert` 1.0.19 on Deno, without colors. Run it
 * with `NO_COLOR=1 deno run --allow-write generate.ts` in this folder after a change of the cases.
 */

import * as std from "jsr:@std/assert@1.0.19";
import { outcomes } from "./cases.ts";

const expected = await outcomes(std);
await Deno.writeTextFile(new URL("./expected.json", import.meta.url), `${JSON.stringify(expected, null, 2)}\n`);
