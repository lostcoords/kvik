// Exits: compiled code leaves for the interpreter in the middle of a call, and the interpreter goes on from there with
// the frames that the code had, one for each inlined function.

const f64 = new Float64Array([1, 2, 3])

// Three levels: leaf leaves at a read past the end, with mid's local and top's sum on its stack.
function leaf(a, i, k) { k = k * 2; const x = a[i]; return x === undefined ? -k : x + k }
function mid(a, i) { const local = i + 0.5; const r = 10 + leaf(a, i, local); return r + local }
function top(a, n) { let s = 0; for (let i = 0; i < n; i++) s += mid(a, i) * 2; return s }
for (let k = 0; k < 3; k++) console.log(top(f64, 3), top(f64, 5))

// A field and a captured variable written before the exit are written back: the interpreter sees them once.
let hits = 0
function count(o, a, i) { o.n += 1; hits++; return a[i] }
function run(o, a, n) { let s = 0; for (let i = 0; i < n; i++) { const v = count(o, a, i); s += v ?? -1 } return s }
const counter = { n: 0 }
for (let k = 0; k < 3; k++) console.log(run(counter, f64, 3), run(counter, f64, 5), counter.n, hits)

// A let before its declaration stays in its dead zone after the exit.
function tdz(a, i) { if (i > 5) { const y = Array.of(i).length; return late + y } let late = 1; return (a[i] ?? 0) + late }
for (let k = 0; k < 3; k++) {
  try { console.log(tdz(f64, 1), tdz(f64, 9)) } catch (e) { console.log(e.name) }
}

// A var that the loop wrote holds its last value at the exit, which compiled code never read.
function carry(a, n) { let s = 0; var last; for (let i = 0; i < n; i++) { if (i === 2) { s += Array.of(i).length; return last + s } last = a[i] ?? 0; s += last } return s }
for (let k = 0; k < 3; k++) console.log(carry(f64, 1), carry(f64, 2), carry(f64, 3))

// An error after the exit names the inlined callers too.
function inner(a, i) { const x = a[i]; if (x === undefined) null.f; return x }
function outer(a, n) { let s = 0; for (let i = 0; i < n; i++) s += inner(a, i); return s }
for (let k = 0; k < 3; k++) {
  try { console.log(outer(f64, 3), outer(f64, 4)) } catch (e) { console.log(e.name, e.stack.split("\n").slice(1, 3).map((line) => line.trim().split(" ")[1]).join(" ")) }
}

// A comparison, a string with charCodeAt, and Math.max on the stack when the code leaves.
function pick(b, v) { return v === undefined ? (b ? 10 : 20) : v }
function stacked(o, s, a, i) { return pick(!(o.x < 1), a[i]) * 2 + pick(o.x < 1, a[i]) + s.charCodeAt(a[i]) }
function maxed(o, a, i) { for (let j = 0; j < 1; j++) o.x += 0; return Math.max(o.x, a[i]) }
const point = { x: 0.5 }
for (let k = 0; k < 3; k++) console.log(stacked(point, "kvik", f64, 1), stacked(point, "kvik", f64, 7), maxed(point, f64, 1), maxed(point, f64, 7))

// The exit of a function that the caller tail-calls.
function last2(a, i) { const x = a[i]; return x === undefined ? 99 : x }
function tail(a, i) { const j = i + 1; return last2(a, j) }
for (let k = 0; k < 3; k++) console.log(tail(f64, 0), tail(f64, 2))

// After an exit, the interpreter calls the function again, whose code leaves again.
function again(a, i, d) { const s = a[i] ?? 0; if (d > 0 && i > 5) { const y = Array.of(d).length; return y + again(a, i - 1, d - 1) } return s }
for (let k = 0; k < 3; k++) console.log(again(f64, 1, 3), again(f64, 9, 3))

// A parameter that the code wrote goes to the interpreter with its new value.
function doubled(a, i) { i = i * 2; const x = a[i]; return x === undefined ? i : x }
for (let k = 0; k < 3; k++) console.log(doubled(f64, 1), doubled(f64, 4))

// A var of another kind on each path, which x++ reads after the exit: the call starts again, so x keeps its value.
function bump(a, i, flag) { var x; if (flag) x = 1; else x = "5"; if (a[i] > 0) { Array.of(1); x++; return x } return 0 }
for (let k = 0; k < 3; k++) console.log(bump(f64, 1, true), bump(f64, 0, true), bump(f64, 2, false))
