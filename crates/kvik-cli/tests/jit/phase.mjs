// The class of the array that a hot function takes changes for good: after 256 misses in a row, its code is dropped,
// and it compiles again for the new class.
function mix(a, i) { const x = a[i & 15] * 3 + 1; return Math.sqrt(x * x + 1) + Math.floor(x / 7) + (x ^ i) }
const f64 = new Float64Array(16).fill(1.5), i32 = new Int32Array(16).fill(2)
let t = 0
for (let k = 0; k < 2000; k++) t += mix(f64, k) + Array.of().length
for (let k = 0; k < 2000; k++) t += mix(i32, k) + Array.of().length
console.log(t)

// After a long phase of hits, a phase of runs that leave early drops the code, which compiles again for the next phase.
function walk(a) { let s = 0; for (let i = 0; i < a.length; i++) s += a[i] * 2; return s }
const big = Array.from({ length: 200 }, (_, i) => i), bad = [1, "x", 3]
let u = 0
for (let k = 0; k < 2000; k++) u += walk(big) + Array.of().length
for (let k = 0; k < 400; k++) u += Number.isNaN(walk(bad)) + Array.of().length
for (let k = 0; k < 2000; k++) u += walk(big) + Array.of().length
console.log(u)
