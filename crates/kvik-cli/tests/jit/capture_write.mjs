// Writes to captured numbers and booleans: kept in registers and written back as the interpreter stores them.
let total = 0
function bump(n) { for (let i = 0; i < n; i++) total += i * 0.5 }
bump(4); bump(4)
bump(4)
console.log(total)

let seen = false
function find(a, x) { for (let i = 0; i < a.length; i++) if ((a[i] ?? 0) === x) seen = true }
const f64 = new Float64Array([1, 2, 3])
find(f64, 9); find(f64, 9)
const before = seen
find(f64, 2)
console.log(before, seen)

// One variable through two closures: the inlined `light` writes `red`, and `shade` reads it after each call.
let red = 0
function light(v) { red = v * 0.5 }
function shade(n) { let s = 0; for (let i = 0; i < n; i++) { light(i); s += red } return s }
let shades = 0
for (let k = 0; k < 300; k++) shades += shade(k % 4)
console.log(shade(4), shade(4), shade(5), red, shades)

// Two closures that held two variables when `step` compiled hold one later: the read sees each write.
function pair() { let c = 0; return [() => { c += 1 }, () => c] }
const [incA, getA] = pair(), [, getB] = pair()
const inc = incA
let get = getB
function step(n) { let s = 0; for (let i = 0; i < n; i++) { inc(); s += get() } return s }
const early = [step(3), step(3)]
get = getA
console.log(early.join(" "), step(3), step(3))

// And two closures that held one variable when `merged` compiled hold two later: each keeps its own.
let bump2 = incA, read2 = getA
function merged(n) { let s = 0; for (let i = 0; i < n; i++) { bump2(); s += read2() } return s }
const joined = [merged(2), merged(2)]
read2 = getB
console.log(joined.join(" "), merged(2), merged(2))

// A value read before a write keeps the old value: as the parameter of an inlined callee, and on the stack.
let kept = 1
function keep(v) { kept = 0; return v }
function use(n) { let s = 0; for (let i = 0; i < n; i++) { kept = i; s += keep(kept) + kept } return s }
function stack(n) { let s = 0; for (let i = 0; i < n; i++) { kept = i; s += kept + (kept = 5) } return s }
console.log(use(4), use(4), stack(4), stack(4), kept)

// A bail after a write runs the call again in the interpreter, which writes once.
let count = 0
function grow(n, rare) { for (let i = 0; i < n; i++) count += 1; if (rare) new Uint8Array(1) }
grow(3, 0); grow(3, 0)
grow(3, 1)
console.log(count)

// The values that the interpreter tells apart: -0, NaN, 2^31, and an integer from a float operation.
let out = 7
function edge(k) { for (let i = 0; i < 1; i++) out = k === 0 ? -0 : k === 1 ? NaN : k === 2 ? 2 ** 31 : 0.5 + 0.5 }
const shown = []
for (let k = 0; k < 4; k++) { edge(k); edge(k); shown.push(Object.is(out, -0) ? "-0" : String(out)) }
console.log(shown.join(" "))

// A boolean written to a captured number, on a path that always runs, keeps the function in the interpreter.
let mixed = 0
function flip(n) { mixed = n > 1; for (let i = 0; i < n; i++) mixed += i }
flip(3); flip(3)
console.log(mixed)
