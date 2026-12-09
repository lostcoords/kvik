function f(a, b) { let s = 0; for (let i = 0; i < 4; i++) s += a + i; return s + b }
f(1.5, 2); f(1.5, 2)
console.log(f(1.5, 2))
const kinds = ["3", true, null, undefined, { valueOf() { return 4 } }]
const seen = []
for (let k = 0; k < 300; k++) {
  const r = f(kinds[k % 5], 2)
  if (k < 5) seen.push(r)
}
console.log(seen.join(" "), f(1.5, 2))

function g(a) { let s = 0; for (let i = 0; i < 4; i++) { s += a[i] ?? 0; a[i] = s + 0.1 } return s }
g(new Float64Array(4)); g(new Float64Array(4))
const arrays = () => [new Float32Array(4), new Int32Array(4), new Uint8Array(4), [1, 2, 3, 4], new Float64Array(2), new Float64Array(4)]
const shown = []
for (let k = 0; k < 400; k++) {
  const list = arrays()
  const a = list[k % 6]
  const r = g(a)
  if (k < 6) shown.push(r + ":" + Array.from(a).join(","))
}
console.log(shown.join(" "))
