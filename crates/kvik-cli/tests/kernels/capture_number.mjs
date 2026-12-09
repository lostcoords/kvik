let n = 4
function f(x) { let s = 0; for (let i = 0; i < n; i++) s += x; return s }
f(2); f(2)
n = 2.5
console.log(f(2))
n = 4
console.log(f(2))
const values = ["3", undefined, null, true]
const seen = []
for (let k = 0; k < 300; k++) {
  n = values[k % 4]
  const r = f(2)
  if (k < 4) seen.push(r)
}
console.log(seen.join(" "))
