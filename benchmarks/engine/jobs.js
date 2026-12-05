/** Promise jobs and timers: the cost of the event loop itself. */

let start = performance.now();
for (let i = 0; i < 1_000_000; i++) await null;
console.log(`jobs/await x1M ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
let chain = Promise.resolve(0);
for (let i = 0; i < 300_000; i++) chain = chain.then((n) => n + 1);
await chain;
console.log(`jobs/then-chain x300k ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
await Promise.all(Array.from({ length: 10_000 }, () => new Promise((resolve) => setTimeout(resolve, 0))));
console.log(`jobs/timers-at-once x10k ${(performance.now() - start).toFixed(1)}`);
