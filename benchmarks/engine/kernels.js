/**
 * The numeric kernels of tui's examples (fluid.ts, shader.ts, and rgb): the machine-code tier of KVIK-61 against the
 * interpreter (run with KVIK_KERNELS=0) and Node. Each case prints `<case> <median milliseconds>`, and throws when the
 * FNV-1a of its output, after one run from the seeded state, is not the one that Node gives: a kernel must be
 * bit-identical.
 */

const W = 200
const H = 120
const N = W * H
const REPS = 9
const CHECKSUMS = { project: -1811030821, advect: 1321550592, plasma: 1830766994, torus: 1361402350 }

// fluid.ts state
const PRESSURE_PASSES = 14
const DRAG = 0.9985
let width = W
let height = H
let u = new Float32Array(N)
let v = new Float32Array(N)
let u0 = new Float32Array(N)
let v0 = new Float32Array(N)
let red = new Float32Array(N)
let red0 = new Float32Array(N)
let pressure = new Float32Array(N)
let divergence = new Float32Array(N)

function seed() {
  const all = [u, v, u0, v0, red, red0, pressure, divergence]
  for (let a = 0; a < all.length; a++) {
    const arr = all[a]
    for (let i = 0; i < arr.length; i++) arr[i] = (((i + a * 7919) * 2654435761) % 1000) / 1000 - 0.5
  }
}

function advect(to, from, step, keep) {
  const maxX = width - 1.001
  const maxY = height - 1.001
  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      const at = x + y * width
      const fromX = Math.max(0, Math.min(maxX, x - step * (u0[at] ?? 0)))
      const fromY = Math.max(0, Math.min(maxY, y - step * (v0[at] ?? 0)))
      const left = fromX | 0
      const top = fromY | 0
      const fx = fromX - left
      const fy = fromY - top
      const corner = left + top * width
      const above = (from[corner] ?? 0) * (1 - fx) + (from[corner + 1] ?? 0) * fx
      const below = (from[corner + width] ?? 0) * (1 - fx) + (from[corner + width + 1] ?? 0) * fx
      to[at] = (above * (1 - fy) + below * fy) * keep
    }
  }
}

function project() {
  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      const at = x + y * width
      divergence[at] =
        -0.5 * ((u[at + 1] ?? 0) - (u[at - 1] ?? 0) + (v[at + width] ?? 0) - (v[at - width] ?? 0))
    }
  }
  pressure.fill(0)
  for (let pass = 0; pass < PRESSURE_PASSES; pass++) {
    for (let y = 1; y < height - 1; y++) {
      for (let x = 1; x < width - 1; x++) {
        const at = x + y * width
        pressure[at] =
          ((divergence[at] ?? 0) +
            (pressure[at - 1] ?? 0) +
            (pressure[at + 1] ?? 0) +
            (pressure[at - width] ?? 0) +
            (pressure[at + width] ?? 0)) *
          0.25
      }
    }
  }
  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      const at = x + y * width
      u[at] = ((u[at] ?? 0) - 0.5 * ((pressure[at + 1] ?? 0) - (pressure[at - 1] ?? 0))) * DRAG
      v[at] =
        ((v[at] ?? 0) - 0.5 * ((pressure[at + width] ?? 0) - (pressure[at - width] ?? 0))) * DRAG
    }
  }
}

// shader.ts state
const sinA = Math.sin(0.7)
const cosA = Math.cos(0.7)
const sinB = Math.sin(0.3)
const cosB = Math.cos(0.3)

function rgb(red, green, blue) {
  const r = Math.round(Math.max(0, Math.min(1, red)) * 255)
  const g = Math.round(Math.max(0, Math.min(1, green)) * 255)
  const b = Math.round(Math.max(0, Math.min(1, blue)) * 255)
  return (r << 16) | (g << 8) | b
}

function plasma(x, y, time) {
  const u = x / height
  const v = y / height
  const value =
    Math.sin(u * 6 + time) +
    Math.sin((v * 5 - time) * 1.3) +
    Math.sin((u + v) * 4 + time * 0.7) +
    Math.sin(Math.hypot(u - 0.9 - Math.sin(time * 0.5), v - 0.5) * 9 - time * 2)
  return rgb(
    0.5 + 0.5 * Math.sin(value * Math.PI),
    0.5 + 0.5 * Math.sin(value * Math.PI + 2.1),
    0.5 + 0.5 * Math.sin(value * Math.PI + 4.2),
  )
}

function distanceTo(x, y, z) {
  const y1 = y * cosA - z * sinA
  const z1 = y * sinA + z * cosA
  const x2 = x * cosB + z1 * sinB
  const z2 = -x * sinB + z1 * cosB
  const ring = Math.hypot(x2, z2) - 1
  const tube = Math.hypot(ring, y1) - 0.38
  return Math.min(tube, y + 1.3)
}

function torus(x, y, time) {
  const u = (x - width / 2) / height
  const v = (height / 2 - y) / height - 0.18
  const length = Math.hypot(u, v, 1.4)
  const dx = u / length
  const dy = v / length
  const dz = 1.4 / length
  let travelled = 0
  let hit = false
  let px = 0
  let py = 0
  let pz = 0
  for (let step = 0; step < 64 && travelled < 12; step++) {
    px = dx * travelled
    py = dy * travelled + 0.9
    pz = dz * travelled - 4.2
    const near = distanceTo(px, py, pz)
    if (near < 0.002) {
      hit = true
      break
    }
    travelled += near
  }
  if (!hit) {
    return rgb(0.05 + v * 0.1, 0.06 + v * 0.15, 0.12 + v * 0.3)
  }
  const e = 0.002
  const nx = distanceTo(px + e, py, pz) - distanceTo(px - e, py, pz)
  const ny = distanceTo(px, py + e, pz) - distanceTo(px, py - e, pz)
  const nz = distanceTo(px, py, pz + e) - distanceTo(px, py, pz - e)
  const n = Math.max(0.000001, Math.hypot(nx, ny, nz))
  const lx = 0.6
  const ly = 0.7
  const lz = -0.4
  const diffuse = Math.max(0, (nx * lx + ny * ly + nz * lz) / n)
  const fog = Math.exp(-travelled * 0.12)
  if (py < -1.29) {
    const check = (Math.floor(px * 1.5) + Math.floor(pz * 1.5 + time)) & 1
    const shade = (check ? 0.55 : 0.2) * (0.4 + diffuse * 0.6) * fog
    return rgb(shade * 0.9, shade * 0.85, shade)
  }
  const hue = Math.atan2(pz, px) + time
  const specular = diffuse ** 24
  return rgb(
    ((0.5 + 0.5 * Math.sin(hue)) * diffuse + 0.08 + specular) * fog,
    ((0.5 + 0.5 * Math.sin(hue + 2.1)) * diffuse + 0.08 + specular) * fog,
    ((0.5 + 0.5 * Math.sin(hue + 4.2)) * diffuse + 0.12 + specular) * fog,
  )
}

// The loop of tui's drawShader: one call for each pixel.
const out = new Int32Array(N)
function frame(shade, time) {
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      out[y * W + x] = shade(x, y, time)
    }
  }
}

function fnv(array) {
  const words = new Uint32Array(array.buffer)
  let h = 2166136261
  for (let i = 0; i < words.length; i++) h = Math.imul(h ^ words[i], 16777619) >>> 0
  return h
}

function bench(name, run, sum) {
  seed()
  run()
  const check = sum()
  const times = []
  for (let i = 0; i < REPS; i++) {
    const t = performance.now()
    run()
    times.push(performance.now() - t)
  }
  times.sort((a, b) => a - b)
  if (check !== CHECKSUMS[name]) throw new Error(`${name}: checksum ${check}, expected ${CHECKSUMS[name]}`)
  console.log(`kernels/${name} ${times[times.length >> 1].toFixed(1)}`)
}

bench("project", project, () => fnv(u) ^ fnv(v) ^ fnv(pressure) ^ fnv(divergence))
bench("advect", () => advect(red, red0, 1, 0.9945), () => fnv(red))
bench("plasma", () => frame(plasma, 1.25), () => fnv(out))
bench("torus", () => frame(torus, 1.25), () => fnv(out))
