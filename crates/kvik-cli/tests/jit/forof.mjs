// for-of loops over plain arrays compile: the iterator is an index in a register, the length is read again at each
// step, and an exit gives the interpreter an array iterator at that index.

// Numbers, with break and continue.
function sum(list) {
  let s = 0
  for (const x of list) {
    if (x < 0) continue
    if (x > 1000) break
    s += x
  }
  return s
}
const numbers = Array.from({ length: 50 }, (_, i) => (i % 7 === 3 ? -i : i * 1.5))
for (let k = 0; k < 3; k++) console.log('sum', sum(numbers), sum([]), sum([5, 2000, 7]))

// Arrays of arrays, destructured in the head of the loop, and nested loops.
function pairs(list) {
  let s = 0
  for (const [a, b = 10] of list) s += a * b
  return s
}
function nested(rows) {
  let s = 0
  for (const row of rows) for (const x of row) s += x
  return s
}
const tuples = [[1, 2], [3, 4], [5], [6, 7, 8]]
const rows = [new Float64Array([1, 2]), new Float64Array([3]), new Float64Array([])]
const plainRows = [[1, 2], [3], []]
for (let k = 0; k < 3; k++) console.log('pairs', pairs(tuples), nested(plainRows), sum(rows[0] ? [1, 2] : []))

// An element that is no number: the code leaves, and the interpreter's iterator goes on from that element.
function mixed(list) {
  let s = 0
  let seen = 0
  for (const x of list) {
    seen++
    s += x
  }
  return s * 1000 + seen
}
const clean = [1, 2, 3, 4, 5, 6]
for (let k = 0; k < 3; k++) console.log('mixed', mixed(clean), mixed([1, 2, 'x', 4]), mixed([1, 2, 3, 4, 5, 6]))

// The loop writes the array: a later step reads the new element. A push leaves; the interpreter sees the new length.
function grow(list) {
  let s = 0
  let i = 0
  for (const x of list) {
    if (i + 1 < list.length) list[i + 1] = list[i + 1] + x
    if (i === 2 && list.length < 6) list.push(100)
    s += x
    i++
  }
  return s * 1000 + list.length
}
for (let k = 0; k < 3; k++) console.log('grow', grow([1, 2, 3, 4]), grow([1, 1]))

// A captured array, and a for-of loop inside a loop of the top level.
const marks = [2, 4, 6]
let total = 0
for (let k = 0; k < 2000; k++) for (const m of marks) total += m * k
console.log('top', total)

// An array with its own Symbol.iterator, then a changed Array.prototype[Symbol.iterator]: the guards keep the code out.
function count(list) {
  let n = 0
  for (const x of list) n += x
  return n
}
const own = [1, 2, 3]
for (let k = 0; k < 3; k++) console.log('count', count(own))
own[Symbol.iterator] = function* () {
  yield 40
  yield 2
}
console.log('own', count(own), count([1, 2, 3]))
const values = Array.prototype[Symbol.iterator]
Array.prototype[Symbol.iterator] = function* () {
  yield 7
}
// console.log iterates arrays too: the iterator comes back first
const changed = count([1, 2, 3])
Array.prototype[Symbol.iterator] = values
console.log('changed', changed)
console.log('restored', count([1, 2, 3]))

// A for-of loop over an array literal of numbers, with an exit in its body: the interpreter gets the literal as an
// array, with an iterator at the next element.
function sides(n, a) {
  let s = 0
  for (let k = 0; k < n; k++) {
    for (const side of [-1, 1, k * 0.5]) {
      s += side * k
      if (side === 600) s += a[0].length
    }
  }
  return s
}
const words = [[1, 2, 3]]
for (let k = 0; k < 3; k++) console.log('sides', sides(1000, words), sides(3, words))
words[0] = 'abcd'
console.log('sides', sides(1300, words))
function empty(n) {
  let s = 0
  for (let k = 0; k < n; k++) for (const x of []) s += x
  return s + n
}
for (let k = 0; k < 3; k++) console.log('empty', empty(100))

// An array whose length is past its elements (a fast array still): the iterator gives undefined up to the length, so
// the guard on the length keeps the code out, also for an array of the rows of another.
function holes(list) {
  let s = 0
  let n = 0
  for (const x of list) {
    s += x === undefined ? 100 : x
    n++
  }
  return s * 1000 + n
}
function rowsOf(rows) {
  let n = 0
  for (const row of rows) for (const x of row) n += x === undefined ? 10 : 1
  return n
}
const longer = [1, 2, 3]
const rowsLonger = [[1, 2], [3]]
for (let k = 0; k < 3; k++) console.log('holes', holes(longer), rowsOf(rowsLonger))
longer.length = 6
rowsLonger[1].length = 4
console.log('holes', holes(longer), rowsOf(rowsLonger))
