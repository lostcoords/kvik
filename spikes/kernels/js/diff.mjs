// A differential test of the kernel tier: run it with KVIK_KERNELS=0 and with kernels on (KVIK_KERNEL_MIN_OPS=0, so
// that the small functions compile too); the output must be the same. Each function runs on every pair of values.

const values = [0, -0, 1, -1, 0.5, -0.5, 1.5, 2.5, -2.5, 3, 7, -7, NaN, Infinity, -Infinity, 31, 32, 33, 2147483647,
  2147483648, -2147483648, -2147483649, 4294967295, 4294967296, 1e10, -1e10, 9007199254740993, 1e300, 5e-324]

const f32 = new Float32Array(8)
const i32 = new Int32Array(8)
const f64 = new Float64Array(8)
const f64bits = new Uint32Array(f64.buffer)

const fns = {
  lt: (a, b) => { if (a < b) return 1; return 0 },
  le: (a, b) => { if (a <= b) return 1; return 0 },
  gt: (a, b) => { if (a > b) return 1; return 0 },
  ge: (a, b) => { if (a >= b) return 1; return 0 },
  eq: (a, b) => { if (a == b) return 1; return 0 },
  ne: (a, b) => { if (a != b) return 1; return 0 },
  seq: (a, b) => { if (a === b) return 1; return 0 },
  sne: (a, b) => { if (a !== b) return 1; return 0 },
  xor: (a, b) => a ^ b,
  sar: (a, b) => a >> b,
  shr: (a, b) => a >>> b,
  imul: (a, b) => Math.imul(a, b),
  mod: (a, b) => a % b,
  min3: (a, b) => Math.min(a, b, 0.25),
  max3: (a, b) => Math.max(a, b, -0),
  max0: (a, b) => Math.max() + a * 0,
  pow: (a, b) => a ** b,
  readF32: (a, b) => (f32[a] ?? 9) + (f32[b] ?? 7),
  readI32: (a, b) => (i32[a] ?? 9) - (i32[b] ?? 7),
  readF64: (a, b) => (f64[a] ?? 9) * 2 + (f64[b] ?? -1),
  writeI32: (a, b) => { i32[1] = a; i32[2] = b; i32[a] = b; return (i32[1] ?? 0) + (i32[2] ?? 0) },
  writeF32: (a, b) => { f32[3] = a; f32[b] = a; return f32[3] ?? 0 },
  writeF64: (a, b) => { f64[4] = b; f64[a] = b; return f64[4] ?? 0 },
  loop: (a, b) => { let s = 0; for (let i = 0; i < 5; i++) { if (i >= a) s += b; else s -= i } return s },
  callKeep: (a, b) => { const s = Math.sin(b); return s + a },
  callLoop: (a, b) => { let s = Math.exp(b); for (let i = 0; i < 3; i++) s += a; return s },
  minNaN: (a, b) => Math.min(f64[7] ?? 0, a + b),
}

const out = new Float64Array(1)
const bits = new Uint32Array(out.buffer)
for (const [name, fn] of Object.entries(fns)) {
  let h = 2166136261
  for (let rep = 0; rep < 3; rep++) {
    for (const a of values) {
      for (const b of values) {
        f32.fill(0.5); i32.fill(5); f64.fill(1.5)
        f64bits[14] = 1; f64bits[15] = 0x7ff00000 // f64[7]: a signaling NaN
        out[0] = fn(a, b)
        h = Math.imul(h ^ bits[0], 16777619) >>> 0
        h = Math.imul(h ^ bits[1], 16777619) >>> 0
        for (let i = 0; i < 8; i++) {
          out[0] = (f32[i] ?? 0) + (i32[i] ?? 0) * 3 + (f64[i] ?? 0) * 7
          h = Math.imul(h ^ bits[0], 16777619) >>> 0
          h = Math.imul(h ^ bits[1], 16777619) >>> 0
        }
      }
    }
  }
  console.log(name, h)
}
