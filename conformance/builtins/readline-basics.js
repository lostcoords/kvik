// node:readline reads lines of a stream.
import { createInterface } from "node:readline";
import { Readable } from "node:stream";

const lines = [];
const reader = createInterface({ input: Readable.from(["one\ntwo\r\nth", "ree"]), crlfDelay: Infinity });
for await (const line of reader) lines.push(line);
console.log(JSON.stringify(lines));
