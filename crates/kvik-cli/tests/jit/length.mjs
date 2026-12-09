// a.length in compiled code: the count of the elements of a plain array, or the native getter of typed arrays. A
// length past the elements, an own length, or a replaced getter fails a guard, and the interpreter reads it.
function sum(a) { let s = 0; for (let i = 0; i < a.length; i++) s += a[i] ?? 0; return s }
function count(a) { let n = 0; for (let i = 0; i < 1; i++) n = a.length; return n }

const plain = [1, 2, 3]
const typed = new Int16Array([4, 5, 6, 7])
console.log(sum(plain), sum(plain), sum(typed), count(typed), count(typed))
plain.push(10)
console.log(sum(plain), count(plain), count(plain))

// `length = n` past the elements keeps a fast array whose length is not its count.
const longer = [1, 2]
longer.length = 5
console.log(sum(longer), count(longer))

// An own length on one typed array, then a replaced getter for all of them.
const own = new Int16Array([1, 1])
Object.defineProperty(own, "length", { value: 7 })
console.log(count(own), sum(own))
const base = Object.getPrototypeOf(Int16Array.prototype)
const getter = Object.getOwnPropertyDescriptor(base, "length").get
Object.defineProperty(base, "length", { get() { return 1 }, configurable: true })
console.log(count(typed), sum(typed))
Object.defineProperty(base, "length", { get: getter, configurable: true })
console.log(count(typed), sum(typed))
