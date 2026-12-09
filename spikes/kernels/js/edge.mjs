const values = [0, -0, 1, -1, 0.5, -0.5, 1.5, -1.5, 2.5, NaN, Infinity, -Infinity, 2147483647, 2147483648, -2147483648,
  -2147483649, 4294967295, 4294967296, 4294967297.5, -4294967297.5, 1e10, -1e10, 9007199254740991, 9007199254740993,
  9223372036854775807, 9223372036854775808, -9223372036854775808, 18446744073709552000, 36893488147419103000, 1e20,
  -1e20, 1e300, -1e300, 5e-324, -5e-324, 31, 32, 33, -1e-300, 123456789.987]
const fns = {
  min: (a, b) => Math.min(a, b), max: (a, b) => Math.max(a, b), int32: (a) => a | 0,
  and: (a, b) => a & b, or: (a, b) => a | b, shl: (a, b) => a << b,
}
const f64 = new Float64Array(1)
const u32 = new Uint32Array(f64.buffer)
for (const [name, f] of Object.entries(fns)) {
  let h = 2166136261
  for (const a of values) for (const b of values) {
    f64[0] = f(a, b)
    h = Math.imul(h ^ u32[0], 16777619) >>> 0
    h = Math.imul(h ^ u32[1], 16777619) >>> 0
  }
  console.log(name, h)
}
