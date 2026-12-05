/** The cost of a call from JavaScript into a native function. */

const encoder = new TextEncoder();
let start = performance.now();
let sink = 0;
for (let i = 0; i < 3_000_000; i++) sink += encoder.encode("").length;
console.log(`calls/encode-empty x3M ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
for (let i = 0; i < 3_000_000; i++) sink += performance.now() > 0 ? 1 : 0;
console.log(`calls/performance-now x3M ${(performance.now() - start).toFixed(1)}`);
if (sink < 0) console.log(sink);
