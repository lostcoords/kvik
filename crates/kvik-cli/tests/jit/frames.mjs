// More exits, from the review of the side exits: frames of every kind of value, deep inlining, and the drop policy.

const f64 = new Float64Array([1, 2, 3])
const plain = [1, 2, 3]
const str = "kvik"
const obj = { x: 2, s: "ab", a: f64 }
// outer frames hold strings, objects, arrays in vars and on the stack
function leaf1(a, i) { const x = a[i]; return x === undefined ? -1 : x }
function mid1(o, s, a, i) { const t = s; const q = o; return q.x + leaf1(a, i) + t.length }
function top1(o, s, a, n) { let r = 0; for (let i = 0; i < n; i++) r += mid1(o, s, a, i) * 2 + s.length; return r }
// exit inside a loop of an inlined callee
function loopy(a, n) { let s = 0; for (let j = 0; j < n; j++) { const v = a[j]; s += v === undefined ? 100 : v } return s }
function top2(a, n) { let t = 0; for (let k = 0; k < 2; k++) t += loopy(a, n + k) + k; return t }
// depth-4 inlining
function d4(a, i) { return a[i] ?? -7 }
function e4(a, i) { const x = a[i]; return x === undefined ? 50 : x }
function d3(a, i) { return 1 + e4(a, i + 1) }
function d2(a, i) { return 2 * d3(a, i) }
function d1(a, i) { const z = i; return d2(a, z) - z }
function top3(a, n) { let s = 0; for (let i = 0; i < n; i++) s += d1(a, i); return s }
// a captured function on the stack when the code leaves
function h(x, y) { return x * 10 + y }
function g4(a, i) { const x = a[i]; return x === undefined ? 0.5 : x }
function top4(a, n) { let s = 0; for (let i = 0; i < n; i++) s += h(g4(a, i), i); return s }
// the callee writes its parameter, which aliases the caller's local
function g5(x, a) { x = x + 1; const v = a[x]; return v === undefined ? x * 100 : v }
function top5(a, n) { let s = n; const r = g5(s, a); return r + s * 1000 }
// a comparison passed as an argument
function g6(b, a, i) { const v = a[i]; return v === undefined ? (b ? 1 : 2) : v + (b ? 10 : 20) }
function top6(a, n) { let s = 0; for (let i = 0; i < n; i++) s += g6(i < 2, a, i) + g6(!(i < 2), a, i); return s }
// fewer and more arguments than parameters
function g7(a, i, k) { const v = a[i]; return v === undefined ? (k === undefined ? 7 : k) : v }
function top7(a, n) { return g7(a, n) + g7(a, n, 3, 4) * 100 }
// exit with a boolean that the translation knows on the stack
function top8(a, i) { const u = a; return (u === undefined) + (a[i] ?? 0) * 2 + (u !== null) }
for (let k = 0; k < 4; k++) {
  console.log(top1(obj, str, f64, 3), top1(obj, str, f64, 5), top1(obj, str, plain, 4))
  console.log(top2(f64, 2), top2(f64, 3), top2(plain, 3))
  console.log(top3(f64, 1), top3(f64, 3), top3(plain, 4))
  console.log(top4(f64, 3), top4(f64, 5))
  console.log(top5(f64, 0), top5(f64, 2), top5(f64, 5))
  console.log(top6(f64, 3), top6(f64, 5))
  console.log(top7(f64, 1), top7(f64, 9))
  console.log(top8(f64, 1), top8(f64, 9), top8(plain, 7))
}
// An exit at the end of a long loop kept the work of the code: it is not a miss, and the code stays.
const ones = new Float64Array(1000).fill(1)
function sum(a, n) { let s = 0; for (let i = 0; i < n; i++) { const v = a[i]; s += v === undefined ? 0 : v } return s }
let t = 0
for (let k = 0; k < 2000; k++) t += sum(ones, 1001)
console.log(t)

// An exit with no loop iteration before it is a miss: code that leaves early at each call is dropped.
function early(a, i) { const v = a[i]; return v === undefined ? -1 : v + 1 }
let e = 0
for (let k = 0; k < 600; k++) e += early(ones, 5000)
console.log(e)

// An error in the outer frame after the inlined one returned names the outer function.
function inn(a, i) { const v = a[i]; return v === undefined ? -1 : v }
function out(a, i) { const r = inn(a, i); if (r < 0) { const y = Array.of(r).length; null.f } return r }
for (let k = 0; k < 3; k++) {
  try { console.log(out(ones, 1), out(ones, 5000)) } catch (e) { console.log(e.name, e.stack.split("\n")[1].trim().split(" ")[1]) }
}

// The resumed call drops the code of the function that left: its frames were made before.
const arr = new Float64Array([1, 2, 3])
function g(a, i) { const x = a[0]; if (i > 5) return globalThis.storm(i); return x + i }
function f(a, i) { return g(a, i) + 1 }
globalThis.storm = (i) => { let s = 0; for (let k = 0; k < 400; k++) s += f("s", 0) === "x" ? 1 : 0; return s }
console.log(f(arr, 0), f(arr, 1), f(arr, 2))
console.log(f(arr, 9))
console.log(f(arr, 9))

// Code whose loop leaves at its first iteration at each call is a miss, and is dropped.
function first(a) { let s = 0; for (let i = 0; i < a.length; i++) s += a[i]; return s }
first([1, 2]); first([1, 2])
const words = ['a', 'b', 'c']
let w
for (let k = 0; k < 600; k++) w = first(words)
console.log(w)
