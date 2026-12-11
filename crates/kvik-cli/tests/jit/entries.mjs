// for-of loops over a.entries() compile: each [index, element] is a literal that the destructuring reads. An element
// that is a plain object of one shape is a record: its fields are read where the shape puts them.

// Numbers, with break and continue.
function weigh(list) {
  let s = 0
  for (const [i, x] of list.entries()) {
    if (x < 0) continue
    if (i > 40) break
    s += i * x
  }
  return s
}
const numbers = Array.from({ length: 50 }, (_, i) => (i % 5 === 2 ? -1 : i * 0.5))
for (let k = 0; k < 3; k++) console.log('weigh', weigh(numbers), weigh([]), weigh([3]))

// Records: the fields of plain objects of one shape, by for-of, by entries, and by index.
function scan(shells) {
  let s = 0
  for (const [index, shell] of shells.entries()) s += index * shell.at + shell.x * shell.count
  return s
}
function byIndex(shells) {
  let s = 0
  for (let i = 0; i < shells.length; i++) s += shells[i].x - shells[i].at
  return s
}
function plain(shells) {
  let s = 0
  for (const shell of shells) if (shell) s += shell.count
  return s
}
const show = [
  { at: -0.5, x: 0.25, count: 150 },
  { at: 1, x: 0.5, count: 110 },
  { at: 2.5, x: 0.75, count: 170 },
]
for (let k = 0; k < 3; k++) console.log('records', scan(show), byIndex(show), plain(show))

// The interpreter goes on where the code leaves: a field that holds no number, an object of another shape, an element
// that is no object.
const strange = [{ at: 1, x: 2, count: 3 }, { at: 'late', x: 2, count: 3 }, { at: 4, x: 5, count: 6 }]
const shaped = [{ at: 1, x: 2, count: 3 }, { x: 2, at: 1, count: 3 }, { at: 4, x: 5, count: 6, more: 1 }]
console.log('leave', scan(strange), byIndex(strange), scan(shaped), byIndex(shaped), plain([show[0], 0, show[1]]))

// A record that changes between calls: a field becomes a string, a field comes, a field goes.
const moving = [
  { at: 1, x: 2, count: 3 },
  { at: 4, x: 5, count: 6 },
]
for (let k = 0; k < 3; k++) console.log('moving', scan(moving))
moving[1].x = 'x'
console.log('moving', scan(moving))
moving[1].x = 7
moving[0].extra = 1
console.log('moving', scan(moving))
delete moving[0].extra
console.log('moving', scan(moving))

// The code writes a field of an object in a register: an element that is the same object is read by the interpreter,
// which sees the write.
function bump(o, rows) {
  let s = 0
  for (const r of rows) {
    o.n += 1
    s += r.n
  }
  return s
}
const counter = { n: 0 }
const others = [{ n: 10 }, { n: 20 }]
for (let k = 0; k < 3; k++) console.log('bump', bump(counter, others))
console.log('bump', bump(counter, [{ n: 1 }, counter, { n: 2 }]), counter.n)

// Writes and destructurings that stay in the interpreter, after the code left.
function write(rows) {
  let s = 0
  for (const r of rows) {
    s += r.n
    r.n = s
  }
  return s
}
function single(list) {
  const [[i, x]] = list.entries()
  return i + x
}
for (let k = 0; k < 3; k++) console.log('write', write([{ n: 1 }, { n: 2 }, { n: 3 }]), single([5, 6]))

// A loop of the top level over the entries of records.
let total = 0
for (let k = 0; k < 2000; k++) for (const [i, shell] of show.entries()) total += i * shell.count + k
console.log('top', total)

// An array with its own entries, a changed Array.prototype.entries, and a Symbol.iterator on the prototype of array
// iterators: the guards keep the code out.
function keys(list) {
  let s = 0
  for (const [i, x] of list.entries()) s += i * 100 + x
  return s
}
const own = [1, 2, 3]
for (let k = 0; k < 3; k++) console.log('keys', keys(own))
own.entries = function* () {
  yield [9, 9]
}
console.log('own', keys(own), keys([1, 2, 3]))
const entries = Array.prototype.entries
Array.prototype.entries = function* () {
  yield [7, 7]
}
console.log('changed', keys([1, 2, 3]))
Array.prototype.entries = entries
console.log('restored', keys([1, 2, 3]))
const arrayIterator = Object.getPrototypeOf([].entries())
arrayIterator[Symbol.iterator] = function () {
  return [[5, 5]][Symbol.iterator]()
}
const turned = keys([1, 2, 3])
delete arrayIterator[Symbol.iterator]
console.log('iterator', turned, keys([1, 2, 3]))

// An object whose shape is its own (after a delete) changes in place: a field that becomes an accessor stays in its
// slot. Its fields are no record's, so the interpreter reads the getter.
function lone(list) {
  let s = 0
  for (const o of list) s += o.x
  return s
}
const alone = [{ x: 1, y: 2, z: 3 }]
delete alone[0].z
for (let k = 0; k < 3; k++) console.log('lone', lone(alone))
Object.defineProperty(alone[0], 'x', { get: () => 5 })
console.log('lone', lone(alone))

// The entries of a row of an array of rows: the guard on entries checks each row that the code loads.
function rowKeys(rows) {
  let s = 0
  for (const row of rows) for (const [i, x] of row.entries()) s += i * 10 + x
  return s
}
const grid = [[1, 2], [3, 4, 5]]
for (let k = 0; k < 3; k++) console.log('rowKeys', rowKeys(grid))
grid[1].entries = function* () {
  yield [100, 100]
}
console.log('rowKeys', rowKeys(grid))
