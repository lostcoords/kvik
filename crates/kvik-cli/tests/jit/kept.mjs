function f(a, b) { let s = 0; for (let i = 0; i < 4; i++) s += a + i; return s + b }
let total = 0
// Array.of, outside the subset, keeps the loop in the interpreter: each call reaches the code of f.
for (let k = 0; k < 1000; k++) total += f(1.5, 2) + Array.of().length
const seen = []
for (let k = 0; k < 300; k++) seen.push(f("3", 2))
console.log(total, seen[0], seen[299], f(1.5, 2))
