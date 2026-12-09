let ta = new Float32Array(4).fill(1)
function sumta(m) { let s = 0; for (let i = 0; i < 4; i++) { s += ta[i] ?? 0; ta[i] = s * m } return s }
sumta(0.1); sumta(0.1)
const replaced = [new Float64Array(4).fill(1), new Int32Array(4).fill(1), new Uint8Array(4).fill(1), [1, 1, 1, 1], new Float32Array(2).fill(1)]
const seenta = []
for (let k = 0; k < 400; k++) {
  ta = replaced[k % 5]
  const r = sumta(0.1)
  if (k < 5) seenta.push(r + ":" + Array.from(ta).join(","))
}
console.log(seenta.join(" "))
