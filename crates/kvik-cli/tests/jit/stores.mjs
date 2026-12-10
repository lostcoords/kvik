// Numbers written into plain arrays, where an element holds a number: an int32 when the number is one, else a float64
// (-0 stays -0). A write past the end, over another value, or into a frozen array is the interpreter's.

const glow = [0, 0, 0, 0]
function brighten(i, v) { glow[i] = Math.max(glow[i] ?? 0, v); return glow[i] }
function run(n) { let s = 0; for (let k = 0; k < n; k++) s += brighten(k & 3, k * 0.5); return s }
for (let k = 0; k < 3; k++) console.log(run(10), glow.join())

const vals = [0, 0, 0, 0, 0, 0, 0]
function put(n) {
  for (let k = 0; k < n; k++) {
    vals[0] = k; vals[1] = -0 * k; vals[2] = 2147483647 + k; vals[3] = -2147483648 - k; vals[4] = 0 / 0
    vals[5] = 1.5 * k; vals[6] = 2 ** 31
  }
  return vals[0]
}
for (let k = 0; k < 3; k++) { put(3); console.log(vals.join(), Object.is(vals[1], -0), Number.isInteger(vals[2])) }

const grow = [1]
function g(n) { for (let k = 0; k < n; k++) grow[k] = k * 2; return grow.length }
for (let k = 0; k < 3; k++) console.log(g(3 + k), grow.join())

const mixed = [1, 2, 3]
function m(n) { let s = 0; for (let k = 0; k < n; k++) { mixed[k] = k; s += k } return s }
for (let k = 0; k < 3; k++) console.log(m(3), mixed.join())
mixed[1] = 'two'
console.log(m(3), mixed.join())

const fr = [1, 2]
function w(a, n) { let s = 0; for (let k = 0; k < n; k++) { a[k & 1] = k; s += a[k & 1] } return s }
for (let k = 0; k < 3; k++) console.log(w(fr, 4))
Object.freeze(fr)
try { console.log(w(fr, 4)) } catch (e) { console.log(e.constructor.name, fr.join()) }
const se = Object.seal([5, 6])
for (let k = 0; k < 3; k++) console.log(w(se, 4), se.join())
