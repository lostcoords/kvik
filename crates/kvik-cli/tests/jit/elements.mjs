// Elements of plain arrays that are arrays: each read takes the array into a slot, with the checks of an entry.

// Typed arrays of one class, read and written through the element; another class leaves for the interpreter.
let fields = [new Float32Array(4).fill(1), new Float32Array(4).fill(2), new Float32Array(4).fill(3)]
function sum(n) {
  let s = 0
  for (let k = 0; k < n; k++) {
    const f = fields[k % 3]
    for (let i = 0; i < 4; i++) { f[i] = f[i] + 1; s += f[i] }
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(sum(6))
fields[1] = new Float64Array(4)
console.log(sum(6), fields[0][0], fields[1][0])

// Plain arrays of numbers inside a plain array; an index past the end leaves.
const rows = [[1, 2], [3, 4], [5, 6]]
function grid(n) { let s = 0; for (let k = 0; k < n; k++) { const r = rows[k] ?? rows[0]; s += r[0] * 10 + r[1] } return s }
for (let k = 0; k < 3; k++) console.log(grid(3), grid(4))

// An element that stops being an array leaves for the interpreter, which reads its property.
const parts = [new Uint8Array(2), new Uint8Array(2)]
function poke(n) { let s = 0; for (let k = 0; k < n; k++) { const p = parts[k & 1]; p[0] = p[0] + 1; s += p[0] } return s }
for (let k = 0; k < 3; k++) console.log(poke(4))
parts[1] = { 0: 7 }
console.log(poke(4), parts[1][0])

// Swapped buffers that an inlined function captures too: one variable, one slot (else the entry would always miss).
let cur = new Float64Array([1]), next = new Float64Array([2])
function readCur() { return cur[0] }
function flipAll(n) { let s = 0; for (let i = 0; i < n; i++) { [cur, next] = [next, cur]; s = s * 10 + readCur() } return s }
for (let k = 0; k < 10; k++) {
  const r = flipAll(3)
  if (k > 6) console.log(r, cur[0])
}

// Destructuring plain arrays: a skipped element is not read, a default never applies to a number, a pattern longer
// than the array leaves in the middle of it with the iterator at its index, and an own Symbol.iterator leaves.
const R = [["a", 1, 2], ["b", 3, 4], ["c", 5]]
function arc(from, n) {
  const [, la = 0, lo = 0] = R[from] ?? []
  let s = 0
  for (let i = 0; i < n; i++) s += la * lo + i
  return s
}
for (let k = 0; k < 3; k++) console.log(arc(k & 1, 5))
function short(from) { const [, la, lo = 9] = R[from]; return la * 10 + lo }
for (let k = 0; k < 3; k++) console.log(short(1), short(2))
const P = [[1, 2], [3, 4]]
function pairs(n) { let s = 0; for (let i = 0; i < n; i++) { const [x, y] = P[i & 1]; s += x * 10 + y } return s }
for (let k = 0; k < 3; k++) console.log(pairs(4))
P[1] = [5, "six"]
console.log(pairs(4))
P[1] = [5, 6]
P[1][Symbol.iterator] = function* () { yield 7; yield 8 }
console.log(pairs(4))

// Strings in a plain array, as the glyphs of a pixel font: read with charCodeAt; a wider string leaves.
const FONT = ['3abc', '2de', '1f']
function widths(n) {
  let s = 0
  for (let k = 0; k < n; k++) { const g = FONT[k % 3] ?? '0'; s += (g.charCodeAt(0) - 48) * 100 + g.charCodeAt(1) }
  return s
}
for (let k = 0; k < 3; k++) console.log(widths(6))
FONT[1] = '2é€'
console.log(widths(6))

// An element of a literal at an index that the translation does not know leaves, with the literal made.
function pickLit(i, n) { let s = 0; for (let k = 0; k < n; k++) { const l = [k, k * 2]; s += k === 2 ? l[i] : l[0] } return s }
for (let k = 0; k < 3; k++) console.log(pickLit(k & 1, 4))
