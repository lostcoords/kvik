// A function tries again: after its code is dropped (here, warm-up calls with another class of typed array), and after
// a kind that early calls see (a captured null before the first frame) stopped it.
function sum(a, n) { let s = 0; for (let i = 0; i < n; i++) s += (a[i] ?? 0) * i; return s }
const f32 = new Float32Array([1.1, 2.2, 3.3]), f64 = new Float64Array([1.1, 2.2, 3.3])
let total = sum(f32, 3) + sum(f32, 3)
for (let k = 0; k < 400; k++) total += sum(f64, 3)
let prev = null
function delta(n) { let s = 0; for (let i = 0; i < n; i++) s += i - prev; return s }
total += delta(3) + delta(3)
for (let k = 0; k < 100; k++) { prev = k; total += delta(3) }
console.log(total)

// Code whose runs keep leaving for the interpreter is dropped once and not compiled again: a new compile would leave on
// the same path.
function boxed(n) { let s = 0; for (let i = 0; i < n; i++) s += i; if (n > 5) return [s].length; return s }
let left = boxed(3) + boxed(3)
for (let k = 0; k < 1500; k++) left += boxed(9)
console.log(left)
