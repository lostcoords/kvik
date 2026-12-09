function f(x) { let s = 0; for (let i = 0; i < 4; i++) s += Math.sin(x + i) + Math.floor(x); return s }
f(1.5); f(1.5)
console.log(f(1.5))
const sin = Math.sin
Math.sin = (x) => 100 * x
const seen = []
for (let k = 0; k < 300; k++) { const r = f(1.5); if (k < 2) seen.push(r) }
console.log(seen.join(" "))
Math.sin = sin

function g(x) { let s = 0; for (let i = 0; i < 4; i++) s += Math.cos(x + i); return s }
g(1.5); g(1.5)
const math = Math
globalThis.Math = { cos: (x) => -x }
const seeng = []
for (let k = 0; k < 300; k++) { const r = g(1.5); if (k < 2) seeng.push(r) }
console.log(seeng.join(" "))
globalThis.Math = math
