function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
let total = fib(27);
let text = "";
for (let i = 0; i < 200000; i++) text += String.fromCharCode(97 + (i % 26));
const map = new Map();
for (let i = 0; i < 200000; i++) map.set("k" + i, i);
const sorted = Array.from({ length: 200000 }, (_, i) => (i * 7919) % 200003).sort((a, b) => a - b);
total += text.length + map.size + sorted[100];
console.log(total > 0);
