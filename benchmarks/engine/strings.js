/** Strings that cross between JavaScript and Rust, small and large. */

const big = "héllo wörld ".repeat(100_000);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
let sink = 0;

let start = performance.now();
for (let i = 0; i < 200; i++) sink += decoder.decode(encoder.encode(big)).length;
console.log(`strings/encode-decode-1.2MB x200 ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
for (let i = 0; i < 300_000; i++) sink += encoder.encode(`short-${i}`).length;
console.log(`strings/encode-short x300k ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
for (let i = 0; i < 200; i++) sink += Buffer.from(big).toString("utf8").length;
console.log(`strings/buffer-1.2MB x200 ${(performance.now() - start).toFixed(1)}`);
if (sink < 0) console.log(sink);
