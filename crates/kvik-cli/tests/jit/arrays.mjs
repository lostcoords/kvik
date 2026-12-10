// Array literals that compiled code makes and never lets go: values, read by destructuring, by a constant index, and
// by length, never allocated.

// A swap of numbers in a loop: each element keeps the value it had when the literal was made.
function fib(n) { let a = 0, b = 1; for (let i = 0; i < n; i++) [a, b] = [b, a + b]; return a }
function flip(n) { let a = 1, b = 2, s = 0; for (let i = 0; i < n; i++) { [a, b] = [b, a]; s = s * 10 + a } return s }
for (let k = 0; k < 3; k++) console.log(fib(30 + k), flip(5 + k))

// A swap of captured typed arrays, as a fluid solver swaps its fields: the variables take the arrays when the code ends.
// The swap after the loop is translated before the one in it: each keeps the arrays of its own path.
let u = new Float32Array(4).fill(1), u0 = new Float32Array(4).fill(2)
function swap(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    ;[u, u0] = [u0, u]
    u[0] = u[0] + 1
    s += u[0] + u0[0]
  }
  ;[u, u0] = [u0, u]
  return s
}
for (let k = 0; k < 3; k++) console.log(swap(5), u[0], u0[0])

// A local keeps the array that its variable held before the write.
let p = new Float64Array([1, 2]), q = new Float64Array([3, 4])
function rotate(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const old = p
    p = q
    q = old
    s += old[0] * 10 + p[0]
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(rotate(3), p[0], q[0])

// An exit after a swap, while a local holds the old array: the frame takes it before the variables let it go.
let w = new Float32Array(2).fill(1), w0 = new Float32Array(2).fill(2)
function swapThenLeave(n, out) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const old = w
    ;[w, w0] = [w0, w]
    w[0] = w[0] + 1
    s += w[0] + w0[0] + old[0]
    if (i === out) s += String(old.length).length
  }
  return s
}
for (let k = 0; k < 4; k++) console.log(swapThenLeave(5, k === 3 ? 2 : -1), w[0], w0[0])

// A literal made before a branch whose one path writes the array of its element: the other path keeps the literal.
let e = new Float64Array([1]), e0 = new Float64Array([2])
function branch(c, n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const p = [e]
    if (c > i) e = e0
    s += p[0][0]
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(branch(k, 3), e[0])

// A write in a loop of an inlined function, while its caller holds a literal of the old array: the caller keeps it.
let g = new Float64Array([0])
function loopy(x, n) { for (let i = 0; i < n; i++) g = x; return [g] }
function nest(p, q, n) { const l1 = loopy(p, 1); const l2 = loopy(q, n); return l1[0][0] * 100 + l2[0][0] * 10 }
for (let k = 0; k < 3; k++) { g = new Float64Array([0]); console.log(nest(new Float64Array([1]), new Float64Array([2]), 3)) }

// Defaults, a pattern longer than the literal, a hole, a literal that an inlined function returns, a constant index.
function pair(x) { return [x, x * 2] }
function parts(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const [a, b, c = 7] = pair(i)
    const [, d] = [a, b]
    s += a + b + c + d + [a, b].length + [a, b][1]
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(parts(10))

// A literal that an exit holds: the interpreter takes one array made from its values, the same through each name.
function made(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    const a = [i, [i + 1]]
    const b = a
    if (i === 7) s += Array.isArray(a) && a === b && a[1][0] === i + 1 ? 100 : -100
    s += a[0]
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(made(10))

// A for-of loop over a literal that holds a string leaves for the interpreter, with the literal made.
function loop(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    if (i === 3) for (const side of [-1, 1, 'x']) s += side === 'x' ? 0 : side * 10
    s += i
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(loop(5))

// Destructuring that would run JS: a `return` on the prototype chain of array iterators (closing [a, b] calls it),
// another iterator, another next. Each is restored before console.log, which iterates arrays too.
function two(n) { let s = 0; for (let i = 0; i < n; i++) { const [a, b] = [i, 1]; s += a * b } return s }
for (let k = 0; k < 3; k++) console.log(two(5))
let closed = 0
Object.prototype.return = function () { closed++; return {} }
const r0 = two(5)
delete Object.prototype.return
const values = Array.prototype[Symbol.iterator]
Array.prototype[Symbol.iterator] = function* () { yield 100; yield 200 }
const r1 = two(5)
Array.prototype[Symbol.iterator] = values
const proto = Object.getPrototypeOf([][Symbol.iterator]())
const next = proto.next
proto.next = function () { return { done: false, value: 3 } }
const r2 = two(5)
proto.next = next
console.log(r0, closed, r1, r2, two(5))
