/** Async file calls: the hand-off to a worker thread and back to the event loop. */

import fs from "node:fs/promises";

const file = import.meta.filename;
let start = performance.now();
for (let i = 0; i < 50_000; i++) await fs.stat(file);
console.log(`fs-async/stat-sequential x50k ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
for (let round = 0; round < 10; round++) await Promise.all(Array.from({ length: 5_000 }, () => fs.stat(file)));
console.log(`fs-async/stat-parallel 10x5000 ${(performance.now() - start).toFixed(1)}`);
