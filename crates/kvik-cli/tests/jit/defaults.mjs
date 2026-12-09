// Default parameters, missing arguments, and `=== undefined`: the translation knows which values are undefined and
// takes only the branch that runs.
function plot(x, y, color, cover = 1) { let s = 0; for (let i = 0; i < 2; i++) s += x + y + color * cover; return s }
function orOne(x) { let s = 0; for (let i = 0; i < 2; i++) s += x === undefined ? 1 : x; return s }
function box(n, cover = 0.5) { let s = 0; for (let i = 0; i < n; i++) s += plot(i, 1, 2, cover) + plot(i, 1, 2); return s }
// QuickJS copies each parameter of a function with a default into a local, a typed array too.
function sum(a, n, scale = 2) { let s = 0; for (let i = 0; i < n; i++) s += (a[i] ?? 0) * scale; return s }
const f64 = new Float64Array([1, 2, 3])

// A missing parameter written inside a branch: the paths disagree on its value, so it stays in the interpreter.
function late(a, b) { let s = 0; if (a > 0) b = 5; for (let i = 0; i < 1; i++) s = b === undefined ? 1 : b; return s }

for (let k = 0; k < 3; k++)
  console.log(plot(1, 2, 3), plot(1, 2, 3, 0.5), plot(1, 2, 3, undefined), orOne(), orOne(4), box(3), box(3, 2),
    sum(f64, 3), sum(f64, 3, 10), late(1), late(-1))
