function f(a, b) { let s = 0; for (let i = 0; i < 4; i++) s += a + i; return s + b }
let total = 0
const seen = []
// Array.of, outside the subset, keeps the loop in the interpreter: each call reaches the code of f. One call in four
// has a string, which fails the guard: 325 misses between 975 hits.
for (let k = 0; k < 1300; k++) {
  if (k % 4 === 3) seen.push(f("3", 2))
  else total += f(1.5, 2) + Array.of().length
}
console.log(total, seen[0], seen[324], f(1.5, 2))
