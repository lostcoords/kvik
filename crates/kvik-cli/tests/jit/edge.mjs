const show = (x) => (Object.is(x, -0) ? "-0" : String(x))
const values = [0, -0, 1, -1, 0.5, -1.5, 31, 32, 33, 2147483647, 2147483648, -2147483648, -2147483649, 4294967295,
  4294967296, 4294967297.5, 9007199254740993, 9223372036854775808, -9223372036854775808, 18446744073709551616, 1e20,
  1e300, 5e-324, NaN, Infinity, -Infinity]

function toInt32(a, b) { return a | 0 }
function and(a, b) { return a & b }
function or(a, b) { return a | b }
function xor(a, b) { return a ^ b }
function shl(a, b) { return a << b }
function sar(a, b) { return a >> b }
function shr(a, b) { return a >>> b }
function imul(a, b) { return Math.imul(a, b) }
function min(a, b) { return Math.min(a, b) }
function max(a, b) { return Math.max(a, b) }
function min3(a, b) { return Math.min(a, b, 0.25) }
function max3(a, b) { return Math.max(a, b, -0) }
function mod(a, b) { return a % b }
function div(a, b) { return a / b }
function pow(a, b) { return a ** b }
function round(a, b) { return Math.round(a) }
function floor(a, b) { return Math.floor(a) + Math.ceil(b) }
function compare(a, b) {
  let s = 0
  if (a < b) s += 1
  if (a <= b) s += 2
  if (a > b) s += 4
  if (a >= b) s += 8
  if (a == b) s += 16
  if (a != b) s += 32
  if (a === b) s += 64
  if (a !== b) s += 128
  return s
}

const bits = new Uint32Array(new Float64Array(1).buffer)
const number = new Float64Array(bits.buffer)
const fold = (h, x) => {
  number[0] = x
  h = Math.imul(h ^ bits[0], 16777619) >>> 0
  return Math.imul(h ^ bits[1], 16777619) >>> 0
}
const fns = { toInt32, and, or, xor, shl, sar, shr, imul, min, max, min3, max3, mod, div, pow, round, floor, compare }
for (const [name, fn] of Object.entries(fns)) {
  let h = 2166136261
  for (const a of values) for (const b of values) h = fold(h, fn(a, b))
  console.log(name, h)
}

// Elements: the read of every index that is not an element, the store of every value that does not fit.
const f32 = new Float32Array(4)
const i32 = new Int32Array(4)
const f64 = new Float64Array(4)
function readF32(a, i) { return a[i] ?? -7 }
function readI32(a, i) { return a[i] ?? -7 }
function readF64(a, i) { return a[i] ?? -7 }
function write(a, i, v) { a[i] = v; return 0 }
const indexes = [0, -0, 1, 2, 3, 4, -1, 0.5, 1.5, 2147483648, 4294967296, 4294967297, 9007199254740993, 1e300, NaN, Infinity, -Infinity]
for (const [name, read, a] of [["readF32", readF32, f32], ["readI32", readI32, i32], ["readF64", readF64, f64]]) {
  a.set([0.1, 2, -3, 4.5])
  console.log(name, indexes.map((i) => show(read(a, i))).join(" "))
}
const stored = [2147483648, 4294967301, -2147483649, 1e20, 9223372036854775808, NaN, Infinity, -Infinity, 1.5, -1.5, -0, 0.1,
  1e40, 16777217, 5e-324]
for (const a of [f32, i32, f64]) {
  const line = []
  for (const v of stored) {
    a.fill(0)
    write(a, 1, v)
    line.push(show(a[1]))
  }
  console.log(a.constructor.name, line.join(" "))
}
for (const a of [f32, i32, f64]) {
  let h = 2166136261
  for (const i of indexes) for (const v of stored) {
    a.fill(9)
    write(a, i, v)
    for (let k = 0; k < 4; k++) h = fold(h, a[k])
  }
  console.log(a.constructor.name, "stores", h)
}
console.log(show(min(0, -0)), show(min(-0, 0)), show(max(-0, 0)), show(max(0, -0)), min(NaN, 1), max(1, NaN), show(round(-0.5)), round(2.5))
console.log(toInt32(2147483648), toInt32(4294967301), toInt32(-2147483649), toInt32(9223372036854775808), toInt32(1e20), toInt32(NaN), toInt32(-1.5), toInt32(Infinity))
