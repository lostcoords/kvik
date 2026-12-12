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

// defineProperty turns Math.tan into an accessor in place: the shape and its property count stay, the guard sees it.
function h(x) { let s = 0; for (let i = 0; i < 4; i++) s += Math.tan(x + i); return s }
h(0.5); h(0.5)
const tan = Math.tan
Object.defineProperty(Math, "tan", { get() { return (x) => 7 * x }, configurable: true })
const seenh = []
for (let k = 0; k < 300; k++) { const r = h(0.5); if (k < 2) seenh.push(r) }
console.log(seenh.join(" "))
Object.defineProperty(Math, "tan", { value: tan, writable: true, configurable: true })

// A condition on the global Math, which no guard checks until a property of it is read, stays a test: it sees Math set
// to 0.
function truth(n) { let s = 0; for (let i = 0; i < n; i++) { if (Math) s += 1; else s += 2; s += !Math ? 10 : 0 } return s }
const truths = []
for (let k = 0; k < 200; k++) truths.push(truth(100))
const realMath = Math
globalThis.Math = 0
truths.push(truth(100))
globalThis.Math = realMath
console.log(truths[0], truths[200])
