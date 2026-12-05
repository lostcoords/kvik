/**
 * Write `expected.json`: what Node gives for each case of `cases.ts`. Run it with `node generate.ts` in this folder
 * after a change of the cases. With a text as argument, it prints the full outcome of each case whose name has the
 * text, and writes nothing.
 */
import { writeFileSync } from "node:fs";
import { cases, outcome, summary } from "./cases.ts";

const filter = process.argv[2];
if (filter === undefined) {
  const expected = cases.map((entry) => ({ name: entry[0], result: summary(outcome(entry[1])) }));
  writeFileSync(
    new URL("./expected.json", import.meta.url),
    `[\n${expected.map((entry) => JSON.stringify(entry)).join(",\n")}\n]\n`,
  );
} else {
  for (const entry of cases.filter((candidate) => candidate[0].includes(filter))) {
    console.log(`${entry[0]}\n  ${outcome(entry[1])}`);
  }
}
