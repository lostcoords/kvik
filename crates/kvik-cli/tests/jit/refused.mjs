// Functions that compiled to wrong code before their guard: each stays in the interpreter now.

// A boolean index reads and writes the property "true", not a[1].
function readTrue(a, n) { const t = true; let s = 0; for (let i = 0; i < n; i++) s += a[t] ?? -1; return s }
function writeTrue(a, n) { const t = true; for (let i = 0; i < n; i++) a[t] = 5; return a[1] ?? -9 }
const a = new Float64Array([10, 20, 30])
for (let k = 0; k < 3; k++) console.log(readTrue(a, 3), writeTrue(new Float32Array(3), 3))

// The guard of fill checks one name: fill under a second name would run the old fill after a replacement.
const nativeFill = Float64Array.prototype.fill
Float64Array.prototype.fill2 = nativeFill
function twoFills(b, n) { let s = 0; for (let i = 0; i < 4; i++) s += i; b.fill(n); b.fill2(n + 1); return s + (b[0] ?? 0) }
const b = new Float64Array(4)
console.log(twoFills(b, 1), twoFills(b, 2))
Float64Array.prototype.fill = function () { throw new Error("replaced fill") }
try { console.log(twoFills(b, 3)) } catch (e) { console.log("threw", e.message) }
Float64Array.prototype.fill = nativeFill

// 70000 terms need more registers than an op can name.
const huge = new Function("x", `return x${" + x * 2".repeat(70000)};`)
Object.defineProperty(huge, "name", { value: "huge" })
console.log(huge(1), huge(1), huge(1))
