// A function tries again: after its code is dropped (here, warm-up calls with a missing argument), and after a kind
// that early calls see (a captured null before the first frame) stopped it.
function sum(a, n = 10) { let s = 0; for (let i = 0; i < n; i++) s += a * i; return s }
let total = sum(1) + sum(1)
for (let k = 0; k < 400; k++) total += sum(k, 100)
let prev = null
function delta(n) { let s = 0; for (let i = 0; i < n; i++) s += i - prev; return s }
total += delta(3) + delta(3)
for (let k = 0; k < 100; k++) { prev = k; total += delta(3) }
console.log(total)
