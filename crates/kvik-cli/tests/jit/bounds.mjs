// A typed-array read without a ?? default: compiled code reads the element, and a place that is not one (past either
// end, a fraction, NaN) leaves for the interpreter, which gives undefined.

// The renderer's `same` and `unchanged`: two reads past the end are both undefined, so equal, where NaN would not be.
const CLUSTER = 0x200000
const grid = (n, c) => ({ chars: new Uint32Array(n).fill(c), styles: new Uint32Array(n), widths: new Uint8Array(n).fill(1), clusters: ["a", "b"] })
let previous = grid(8, 0x41)
function same(next, at) {
  if (previous === null) return false
  const char = next.chars[at]
  const before = previous.chars[at]
  if (next.styles[at] !== previous.styles[at] || next.widths[at] !== previous.widths[at]) return false
  if (char >= CLUSTER && before >= CLUSTER) return next.clusters[char - CLUSTER] === previous.clusters[before - CLUSTER]
  return char === before
}
function unchanged(next, start, end) {
  if (previous === null) return false
  const chars = next.chars, before = previous.chars
  for (let at = start; at < end; at++) if (chars[at] !== before[at]) return false
  for (let at = start; at < end; at++) if (next.styles[at] !== previous.styles[at]) return false
  return true
}
const next = grid(8, 0x41)
next.chars[3] = 0x42
const cluster = grid(8, CLUSTER)
for (let k = 0; k < 3; k++) {
  console.log(same(next, 0), same(next, 3), same(next, 8), same(next, -1), same(next, 1.5), same(next, NaN))
  console.log(unchanged(next, 0, 3), unchanged(next, 0, 4), unchanged(next, 4, 12), unchanged(next, 6, 12))
}
previous = grid(8, CLUSTER)
console.log(same(cluster, 0))

// Past the end is undefined, which no number equals.
function missing(a, i) { return a[i] === undefined }
const f64 = new Float64Array([1, 2])
for (let k = 0; k < 3; k++) console.log(missing(f64, 0), missing(f64, -0), missing(f64, 2), missing(f64, -1), missing(f64, 0.5))
console.log(missing(f64, 2 ** 32), missing(f64, Infinity), missing(f64, 1e300), missing(f64, NaN))

// A view that tracks a resizable buffer, shrunk between calls, and a detached one: the length of each entry counts.
const rab = new ArrayBuffer(32, { maxByteLength: 64 })
const tracking = new Float64Array(rab)
console.log(missing(tracking, 3), missing(tracking, 3))
rab.resize(16)
console.log(missing(tracking, 1), missing(tracking, 3))
const moved = new Float64Array(2)
console.log(missing(moved, 1), missing(moved, 1))
moved.buffer.transfer()
console.log(missing(moved, 1), missing(moved, 0))

// Reads before the writes: a read past the end leaves before any write, so the interpreter writes once.
function swap(a, i, j) { const x = a[i], y = a[j]; a[i] = y; a[j] = x; return x + y }
const s = new Int32Array([1, 2, 3])
console.log(swap(s, 0, 1), swap(s, 1, 2), swap(s, 0, 5), swap(s, -1, 2), s.join())

// A read after a write leaves after it: the interpreter goes on from the read, so it adds once.
function copy(src, dst, n) { for (let i = 0; i < n; i++) dst[i] = (dst[i] ?? 0) + src[i]; return n }
const into = new Float64Array(4)
console.log(copy(f64, into, 2), copy(f64, into, 2), copy(f64, into, 4), into.join())

// The same through an inlined read: the caller's frame goes on at its call, and the callee's at its read.
function peek(a, i) { return a[i] }
function poke(a, i) { a[0] = i; return peek(a, i) }
const poked = new Float64Array(2)
console.log(poke(poked, 1), poke(poked, 1), poke(poked, 2), poked.join())
