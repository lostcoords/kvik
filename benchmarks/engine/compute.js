/** Pure JavaScript: the interpreter, the allocator, and the collector, with no native call. */

const start = performance.now();
const items = [];
for (let i = 0; i < 300_000; i++) items.push({ id: i, name: `n${i}`, tags: ["a", "b"] });
const parsed = JSON.parse(JSON.stringify(items));
let count = 0;
for (const item of parsed) if (/n\d+5$/.test(item.name)) count++;
const map = new Map();
for (let i = 0; i < 300_000; i++) map.set(`k${i}`, i);
console.log(`compute/json-regex-map ${(performance.now() - start).toFixed(1)}`);
if (count < 0) console.log(count);
