// Object literals that compiled code makes and never lets go: values in registers, read by destructuring and by
// field reads, never allocated.

let width = 3
let height = 4
function size() { return { width, height } }
function area(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const { width, height: tall } = size()
    s += width * tall + i
  }
  return s
}
for (let k = 0; k < 3; k++) { width = k + 2; console.log(area(10)) }

// A literal for an inlined callee, a nested one, and a field read after the variable it came from changed.
function len(p) { return Math.hypot(p.x, p.y) }
function walk(n) {
  let s = 0
  let x = 1
  for (let i = 0; i < n; i++) {
    const p = { x, y: i, q: { r: 2 } }
    x = 10
    s += len(p) + p.x + p.q.r
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(walk(5).toFixed(6))

// A field that the literal lacks leaves for the interpreter, which reads the prototype chain.
function missing(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const p = { a: i }
    s += i > 6 ? (p.b === undefined ? 100 : 200) : p.a
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(missing(10))

// Destructuring of an object argument.
function spread(o, n) { let s = 0; for (let i = 0; i < n; i++) { const { x, y } = o; s += x * y } return s }
for (let k = 0; k < 3; k++) console.log(spread({ x: 2, y: 5 }, 4))

// A literal that a later exit still holds: the call starts again in the interpreter, before any write.
function held(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const p = { a: i }
    if (i === 7) s += [p].length
    s += p.a
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(held(10))

// A literal that leaves the code stays in the interpreter: a return, and a write into an array.
function made(x) { for (let i = 0; i < 2; i++) x += i; return { x } }
const kept = []
function store(n) { for (let i = 0; i < n; i++) kept[i] = { i }; return kept.length }
for (let k = 0; k < 3; k++) console.log(made(k).x, store(3))
