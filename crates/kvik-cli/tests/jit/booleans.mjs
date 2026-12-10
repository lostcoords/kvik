// Booleans returned and passed: a function returns a boolean as one, an inlined one gives its caller a boolean, and a
// boolean argument is guarded at each entry.

// tui's isControl, alone and inlined into a loop that branches on it and adds it.
function isControl(c) { return c < 0x20 || (c >= 0x7f && c <= 0x9f) }
function controls(n) { let k = 0, sum = 0; for (let i = 0; i < n; i++) { if (isControl(i)) k++; sum += isControl(i) } return k * 1000 + sum }
for (let k = 0; k < 3; k++) console.log(isControl(0x10), isControl(0x41), isControl(0x80), isControl(NaN), controls(200))

// A comparison returned as is, a known boolean, and one compared === to a boolean.
function below(a, b) { for (let i = 0; i < 2; i++) a += i; return a < b }
function never(n) { for (let i = 0; i < n; i++) n -= 0; return false }
function isTrue(c) { for (let i = 0; i < 2; i++) c += 0; return isControl(c) === true }
for (let k = 0; k < 3; k++) console.log(below(1, 5), below(9, 5), below(NaN, 5), never(3), isTrue(3), isTrue(65))

// A boolean negated is -0 or -1, and a boolean index of charCodeAt is 0 or 1.
function negated(c) { for (let i = 0; i < 2; i++) c += 0; return -isControl(c) }
function code(s, at) { return s.charCodeAt(at) }
for (let k = 0; k < 3; k++) console.log(Object.is(negated(65), -0), negated(1), code("ab", true), code("ab", false))

// A boolean where a number is wanted: === with a number and ++ stay in the interpreter, and a write to a captured
// number leaves for it.
function strictOne(c) { for (let i = 0; i < 2; i++) c += 0; return isControl(c) === 1 }
function bump(flag) { for (let i = 0; i < 2; i++) flag++; return flag }
let count = 0
function store(c) { let s = 0; for (let i = 0; i < 8; i++) { if (i === 5) count = isControl(c); s += i } return s }
for (let k = 0; k < 3; k++) console.log(strictOne(3), bump(true), store(3), count)

// A function that returns a boolean on one path and a number on another stays in the interpreter.
function mixed(x) { for (let i = 0; i < 2; i++) x += 0; if (x > 0) return true; return 0 }
for (let k = 0; k < 3; k++) console.log(mixed(1), mixed(-1))

// tui's packedColor with its boolean argument; a boolean argument returned stays a boolean.
function packedColor(id, background) { return background ? id & 0x7fff : (id >>> 15) & 0x7fff }
function echo(flag, n) { let s = 0; for (let i = 0; i < n; i++) s += i; return flag }
function flip(flag, n) { for (let i = 0; i < n; i++) flag = !flag; return flag === false }
for (let k = 0; k < 3; k++) console.log(packedColor(0x12345678, true), packedColor(0x12345678, false), echo(true, 3), echo(false, 3), flip(true, 3), flip(false, 4))

// A number, undefined, or a string where a boolean was: each fails the guard, until the code is dropped.
let total = 0
for (let k = 0; k < 300; k++) total += packedColor(0x12345678, k % 3 === 0 ? 1 : k % 3 === 1 ? undefined : "")
console.log(total, echo(1, 2), echo(undefined, 2), echo(0, 2))
