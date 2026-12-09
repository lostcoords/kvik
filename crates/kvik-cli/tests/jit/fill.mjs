const fa = new Float32Array(4)
function f(v) { fa.fill(v); let s = 0; for (let i = 0; i < 4; i++) s += fa[i] ?? 0; return s }
f(1.5); f(1.5)
console.log(f(2.5))
Float32Array.prototype.fill = function () { return this }
const seen = []
for (let k = 0; k < 300; k++) { const r = f(3.5); if (k < 2) seen.push(r) }
console.log(seen.join(" "))

const fb = new Float64Array(4)
function g(v) { fb.fill(v); let s = 0; for (let i = 0; i < 4; i++) s += fb[i] ?? 0; return s }
g(1.5); g(1.5)
console.log(g(2.5))
fb.fill = function () { return this }
const seeng = []
for (let k = 0; k < 300; k++) { const r = g(3.5); if (k < 2) seeng.push(r) }
console.log(seeng.join(" "))
