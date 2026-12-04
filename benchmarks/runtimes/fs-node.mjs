import { readFile, writeFile } from "node:fs/promises";
const text = "x".repeat(1 << 20);
await writeFile("out-node.txt", text);
let total = 0;
for (let i = 0; i < 50; i++) total += (await readFile("out-node.txt", "utf8")).length;
console.log(total);
