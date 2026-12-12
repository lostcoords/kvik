import { createReadStream, createWriteStream, writeFileSync } from "node:fs";
import { pipeline } from "node:stream/promises";

writeFileSync("in.bin", Buffer.alloc(32 << 20, 7));
await pipeline(createReadStream("in.bin"), createWriteStream("copy.bin"));

const lines = createWriteStream("lines.txt");
for (let i = 0; i < 100_000; i++) {
  if (!lines.write(`line ${i}\n`)) await new Promise((resolve) => lines.once("drain", resolve));
}
await new Promise((resolve) => lines.end(resolve));

let bytes = 0;
for await (const chunk of createReadStream("copy.bin")) bytes += chunk.length;
for await (const chunk of createReadStream("lines.txt", "utf8")) bytes += chunk.length;
console.log(bytes);
