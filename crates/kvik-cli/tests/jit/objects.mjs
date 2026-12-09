// Objects as arguments, captures, and fields: number and boolean fields read and written, written back as the
// interpreter stores them; an object of another shape, a frozen one, a getter, a field of another kind, or one object
// passed twice to code that writes it runs in the interpreter.
const show = (o) => JSON.stringify(o, (k, v) => (Object.is(v, -0) ? "-0" : typeof v === "number" && !Number.isFinite(v) ? String(v) : v))

// Reads and writes of number fields, ++, +=, and a field that holds a typed array.
function writeNumber(out, value) {
  let divisor = 1
  for (let i = 0; i < 1; i++) while (divisor * 10 <= value) divisor *= 10
  let length = out.length
  while (divisor > 0) {
    out.bytes[length++] = 0x30 + (((value / divisor) | 0) % 10)
    divisor = (divisor / 10) | 0
  }
  out.length = length
}
const out = { bytes: new Uint8Array(32), length: 0 }
for (const v of [7, 42, 1234, 0]) writeNumber(out, v)
console.log(out.length, String.fromCharCode(...out.bytes.subarray(0, out.length)))

// Nested objects, booleans, and the values a write-back must keep: -0, NaN, 2^31, a float 1.0.
function edges(o, x) { for (let i = 0; i < 1; i++) { o.p.n = -x * 0; o.q = x / 0 - x / 0; o.r = 2147483648 + x * 0; o.s = 0.5 + 0.5; o.on = x > 0 } return 0 }
const e = { p: { n: 1 }, q: 1, r: 1, s: 2, on: false }
edges(e, 1); edges(e, 1)
console.log(show(e), Object.is(e.p.n, -0))

// A captured object, and an object passed to an inlined callee.
const pointer = { x: 1, y: 2, moved: false }
function move(dx) { for (let i = 0; i < 1; i++) { pointer.x += dx; pointer.moved = true } return pointer.x + pointer.y }
function bump(o, d) { o.x = o.x + d; return o.x }
function viaCallee(o, n) { let s = 0; for (let i = 0; i < n; i++) s += bump(o, 1); return s }
console.log(move(1), move(2), move(3), show(pointer), viaCallee({ x: 0 }, 3), viaCallee({ x: 10 }, 2))

// Aliasing: compiled with two objects, called with one object twice.
function swapAdd(a, b) { for (let i = 0; i < 1; i++) { a.x = 1; b.x = 2 } return a.x }
const a1 = { x: 0 }, b1 = { x: 0 }
console.log(swapAdd(a1, b1), swapAdd(a1, b1), swapAdd(a1, a1), a1.x)

// The guards: another shape, a frozen object (strict mode throws), a getter, a field of another kind.
function inc(o) { for (let i = 0; i < 1; i++) o.n++; return o.n }
const g = { n: 1 }
inc(g); inc(g)
console.log(inc({ n: 5, extra: 1 }), inc(g))
const frozen = Object.freeze({ n: 1 })
try { inc(frozen); console.log("no throw") } catch (err) { console.log(err.name) }
Object.defineProperty(g, "n", { get() { return 100 }, set(v) {}, configurable: true })
console.log(inc(g))
console.log(inc({ n: "x" }))
