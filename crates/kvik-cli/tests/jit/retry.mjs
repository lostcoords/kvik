// A function tries again: after its code is dropped (here, warm-up calls with another class of typed array), and after
// a kind that early calls see (a captured null before the first frame) stopped it. Each loop that calls reads Array.of,
// outside the subset, so the loop stays in the interpreter and its calls reach the code of the function.
function sum(a, n) { let s = 0; for (let i = 0; i < n; i++) s += (a[i] ?? 0) * i; return s }
const f32 = new Float32Array([1.1, 2.2, 3.3]), f64 = new Float64Array([1.1, 2.2, 3.3])
let total = sum(f32, 3) + sum(f32, 3)
for (let k = 0; k < 400; k++) total += sum(f64, 3) + Array.of().length
let prev = null
function delta(n) { let s = 0; for (let i = 0; i < n; i++) s += i - prev; return s }
total += delta(3) + delta(3)
for (let k = 0; k < 100; k++) { prev = k; total += delta(3) + Array.of().length }
console.log(total)

// Code whose runs keep starting again in the interpreter is dropped once and not compiled again: a new compile would
// start again on the same path. v is an array on one path and a number on the other, which no exit can give while
// a later read needs it.
function boxed(a, n) { let s = 0; for (let i = 0; i < n; i++) s += i; let v = s; if (n > 5) v = a; if (n > 5) return Array.of(s).length + (v === a); return s }
const box = new Float64Array(1)
let left = boxed(box, 3) + boxed(box, 3)
for (let k = 0; k < 1500; k++) left += boxed(box, 9) + Array.of().length
console.log(left)
