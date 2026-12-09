// A loop with calls and many constants that runs long enough for the interrupt counter to run out about every
// 10000 loop heads: the poll saves and restores the scratch registers without touching a constant of the next call.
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

const width = 100
const height = 60
let hash = 2166136261
for (let frame = 0; frame < 3; frame++)
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) hash = Math.imul(hash ^ torus(x, y, 1.25 + frame), 16777619) >>> 0
console.log(hash)
