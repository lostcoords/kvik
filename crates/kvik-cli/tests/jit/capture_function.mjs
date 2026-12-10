let m = 2
let h = (x) => x * m
function useh(x) { let s = 0; for (let i = 0; i < 4; i++) s += h(x + i); return s }
useh(1); useh(1)
console.log(useh(1))
m = 5
console.log(useh(1))
m = 0.5
console.log(useh(1))
const seenh = []
const hs = [(x) => x * 3, 7, (x) => x - 1]
for (let k = 0; k < 300; k++) {
  h = hs[k % 3]
  try { const r = useh(1); if (k < 3) seenh.push(r) } catch (e) { if (k < 3) seenh.push(e.constructor.name) }
}
console.log(seenh.join(" "))

// A function argument written to a local and called through it: the local names the same function, which a guard
// checks. Array.of keeps the calling loop in the interpreter, so each call reaches the code of viaLocal.
function viaLocal(g, n) {
  const h = g
  let s = 0
  for (let i = 0; i < n; i++) s += h(i)
  return s
}
const twice = (x) => x * 2
const thrice = (x) => x * 3
viaLocal(twice, 4)
viaLocal(twice, 4)
const local = []
for (let k = 0; k < 300; k++) {
  const r = viaLocal(thrice, 4) + Array.of().length
  if (k < 3) local.push(r)
}
console.log(viaLocal(twice, 4), local.join(" "))
