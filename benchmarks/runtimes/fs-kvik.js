import { readTextFile, writeTextFile } from "kvik:fs";
const text = "x".repeat(1 << 20);
await writeTextFile("out-kvik.txt", text);
let total = 0;
for (let i = 0; i < 50; i++) total += (await readTextFile("out-kvik.txt")).length;
console.log(total);
