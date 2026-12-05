/** Sync file calls: a native call, a system call, and an object or an error for each. */

import fs from "node:fs";
import path from "node:path";

const file = path.join(import.meta.dirname, "fs-sync.js");
let sink = 0;

let start = performance.now();
for (let i = 0; i < 200_000; i++) if (fs.statSync(file).isFile()) sink++;
console.log(`fs-sync/statSync x200k ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
for (let i = 0; i < 200_000; i++) if (fs.existsSync("/no/such/file")) sink++;
console.log(`fs-sync/existsSync-missing x200k ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
for (let i = 0; i < 50_000; i++) sink += fs.readFileSync(file, "utf8").length;
console.log(`fs-sync/readFileSync-utf8 x50k ${(performance.now() - start).toFixed(1)}`);
if (sink < 0) console.log(sink);
