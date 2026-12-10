// A function past a limit of the translation stays in the interpreter: each one reaches its own refusal.
const make = (source) => (0, eval)(source)
const range = (n, f) => Array.from({ length: n }, (_, i) => f(i)).join("")

// 129 captured numbers: more than the 128 captures.
const tooManyCaptures = make(`(() => { ${range(129, (i) => `let c${i} = ${i};`)}
  return function tooManyCaptures(n) { let s = 0; for (let i = 0; i < n; i++) s += ${range(129, (i) => `c${i} + `)}0; return s } })()`)

// 65 captured typed arrays: more than the 64 array slots.
const tooManyArrays = make(`(() => { ${range(65, (i) => `const a${i} = new Float64Array(1).fill(${i});`)}
  return function tooManyArrays(n) { let s = 0; for (let i = 0; i < n; i++) s += ${range(65, (i) => `(a${i}[0] ?? 0) + `)}0; return s } })()`)

// 17 Math functions: more than the 16 guards.
const names = ["sin", "cos", "tan", "exp", "log", "sqrt", "abs", "floor", "ceil", "round", "trunc", "atan", "asin", "acos", "cbrt", "log2", "log10"]
const tooManyMath = make(`(function tooManyMath(x) { let s = 0; for (let i = 0; i < 2; i++) s += ${names.map((m) => `Math.${m}(x)`).join(" + ")}; return s })`)

// Eight small functions that inline each other: deeper than 4, and than the 2 more levels of a small function.
const tooDeep = make(`(() => { ${range(8, (i) => `const d${i} = (x) => ${i === 7 ? "x + 1" : `d${i + 1}(x) + 1`};`)}
  return function tooDeep(n) { let s = d0(n); for (let i = 0; i < n; i++) s += i; return s } })()`)

// 257 locals: more than 256.
const tooManyLocals = make(`(function tooManyLocals(n) { ${range(257, (i) => `let v${i} = n + ${i}; `)} let s = 0; for (let i = 0; i < n; i++) s += v0 + v256; return s })`)

// A boolean and a number meet at a join, and two arrays meet at a join.
function boolMeetsNumber(c, n) { let s = 0; for (let i = 0; i < n; i++) s += (c > i ? true : 1) * 2; return s }
function arraysMeet(a, b, n) { let s = 0; for (let i = 0; i < n; i++) s += (i > 0 ? a : b)[0] ?? 0; return s }
const a = new Float64Array(1).fill(3)
const b = new Float64Array(1).fill(5)

for (let k = 0; k < 3; k++)
  console.log(tooManyCaptures(2), tooManyArrays(2), tooManyMath(0.5).toFixed(6), tooDeep(3), tooManyLocals(2),
    boolMeetsNumber(1, 3), arraysMeet(a, b, 3))
