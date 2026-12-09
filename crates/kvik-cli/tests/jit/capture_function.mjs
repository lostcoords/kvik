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
