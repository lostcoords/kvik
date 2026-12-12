// A local that holds undefined at the head of a loop and a number at its jump back compiles: its value and a flag of
// undefined in registers. A test for undefined or null reads the flag; another read leaves for the interpreter when it
// holds undefined.

// The last value, the best value, and a value that a branch writes; the tests of the flag in each form.
function last(n) {
  let x
  for (let i = 0; i < n; i++) x = i * 2
  return x === undefined ? -1 : x
}
function best(a) {
  let b
  for (let i = 0; i < a.length; i++) if (b === undefined || a[i] > b) b = a[i]
  return b ?? -1
}
function late(n) {
  let x
  const none = null
  for (let i = 0; i < n; i++) if (i > 3) x = i
  return (undefined === x ? 100 : 0) + (x == null ? 10 : 0) + (x != undefined ? x : 0) + (none === x ? 1000 : 0)
}
function strictNull(n) {
  let x
  const none = null
  for (let i = 0; i < n; i++) x = i
  return (none === x ? 1 : 0) + (none !== x ? 2 : 0)
}
for (let k = 0; k < 3; k++) console.log('null', strictNull(0), strictNull(4))
function reset(n) {
  let x
  let s = 0
  for (let i = 0; i < n; i++) {
    x = i % 3 === 0 ? undefined : i
    if (x !== undefined) s += x
  }
  return s * 10 + (x === undefined ? 1 : 0)
}
function clear(n) {
  let x
  let s = 0
  for (let i = 0; i < n; i++) {
    if (i % 4 === 2) x = undefined
    else x = i
    s += x ?? 100
  }
  return s * 10 + (x === undefined ? 1 : 0)
}
const values = new Float64Array([3, 9, 2, 7])
for (let k = 0; k < 3; k++) console.log('tests', last(10), last(0), best(values), best([]), late(10), late(2), reset(10), clear(7), clear(3))

// Arithmetic on undefined leaves: the interpreter gives NaN, and goes on with the loop.
function sum(n) {
  let x
  let s = 0
  for (let i = 0; i < n; i++) {
    s += x
    x = i
  }
  return s
}
function chain(n) {
  let x
  let s = 0
  for (let i = 0; i < n; i++) s += x = i
  return s + x
}
for (let k = 0; k < 3; k++) console.log('reads', sum(5), sum(0), chain(5))

// An exit in the body, with the variable in the frame: the interpreter takes undefined, or its number.
function first(list) {
  let found
  for (let i = 0; i < list.length; i++) {
    const v = list[i]
    if (found === undefined && v > 2) found = i
  }
  return found ?? -1
}
for (let k = 0; k < 3; k++) console.log('first', first([1, 5, 7]), first([1, 2]))
console.log('first', first([1, 'x', 5]), first(['x', 1]), first([4, 'x']))

// The same function inlined in a loop, and a variable that takes a boolean, which stays out.
function pick(a) {
  let m
  for (let i = 0; i < a.length; i++) if (m === undefined || a[i] < m) m = a[i]
  return m ?? 0
}
function total(rows) {
  let s = 0
  for (let r = 0; r < rows; r++) s += pick(values) * r
  return s
}
function mixed(n) {
  let x
  for (let i = 0; i < n; i++) x = i > 2 ? true : i
  return x === undefined ? -1 : x === true ? 99 : x
}
for (let k = 0; k < 3; k++) console.log('more', total(10), mixed(5), mixed(2), mixed(0))

// Its read that meets another value at a join keeps the test for undefined: the join refuses it.
function joined(a, c) {
  let m
  for (let i = 0; i < a.length; i++) if (a[i] > 2) m = a[i]
  return [(c ? 5 : m) === undefined ? 1 : 2, (c ? 5 : m) ?? 7, (c ? 5 : m) == null]
}
for (let k = 0; k < 4; k++) console.log('joined', joined([3], false), joined([1], false), joined([1], true))
