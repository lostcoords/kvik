// Loops of code that the interpreter runs compile by themselves (OSR): the top level, a function outside the subset, a
// generator, an async function. Each case targets one path of the entry, the exits, or the guards.

// A loop of the top level, whose variables closures capture: they are read and written through their cells.
let total = 0
let scale = 0.5
for (let i = 0; i < 5000; i++) total += i * scale
console.log('top', total)

// A function outside the subset (console.log), which runs once: its loops compile, and the code after them reads what
// they wrote.
function main(n) {
  console.log('main starts')
  const a = new Float64Array(n)
  let s = 0
  for (let i = 0; i < n; i++) {
    a[i] = i * 1.5
    s += a[i]
  }
  return `${s} ${a[n - 1]}`
}
console.log('main', main(3000))

// A local that a closure captures, written by the loop and by the inlined closure: both see each write.
function shared() {
  let count = 0
  const bump = (d) => {
    count += d
    return count
  }
  let last = 0
  for (let i = 0; i < 4000; i++) {
    count += 1
    last = bump(i & 3)
  }
  console.log('shared', count, last, bump(0))
}
shared()

// A break out of the loop, with a value outside the subset in a variable that the loop leaves alone.
function found() {
  const seen = new Map([[1, 'one']])
  let at = -1
  for (let i = 0; i < 100000; i++) {
    if (i * i > 9000000) {
      at = i
      break
    }
  }
  return `${at} ${seen.get(1)}`
}
console.log('break', found())

// A return from inside the loop returns from the function: a number, a boolean, nothing.
function firstAbove(limit) {
  console.log('firstAbove starts')
  for (let i = 0; ; i++) if (i * 3 > limit) return i
}
function hasSquare(n) {
  console.log('hasSquare starts')
  for (let i = 0; i < n; i++) if (i * i === n) return true
  return false
}
console.log('return', firstAbove(10000), hasSquare(9409), hasSquare(9410))

// An exit in the middle of the loop, in a function that it inlined: the interpreter goes on with both frames.
function at(a, i) {
  return a[i] * 2
}
function sumAt(a, n) {
  console.log('sumAt starts')
  let s = 0
  for (let i = 0; i < n; i++) s += at(a, i)
  return s
}
const plain = Array.from({ length: 2000 }, (_, i) => i)
plain[1500] = '7'
console.log('exit', sumAt(plain, 2000))

// A variable of another kind at later entries: the guard fails, the interpreter runs the loop, and the code is dropped.
function kinds(x, n) {
  let s = 0
  for (let i = 0; i < n; i++) s += x + i
  return typeof s === 'string' ? s.length : s
}
let lengths = 0
for (let k = 0; k < 400; k++) lengths += kinds(k ? 'a' : 1.5, 100) + String(k).length
console.log('kinds', lengths, kinds(2, 1000))

// A variable that the loop writes before it reads it: any value at entry; the code after the loop does not read it.
function temps(n) {
  console.log('temps starts')
  let s = 0
  for (let i = 0; i < n; i++) {
    const v = i * 2
    s += v
  }
  return s
}
console.log('temps', temps(1000), temps(2000))

// A jump out of the inner loop to the next step of the outer one, and nested loops: the inner compiles first, then the
// outer.
function grid(w, h) {
  console.log('grid starts')
  let s = 0
  outer: for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (x > y) continue outer
      s += x * y
    }
  }
  return s
}
console.log('grid', grid(300, 300))

// A loop in a try block keeps its catch offset on the stack: it stays in the interpreter, and still gives the result.
function guarded(n) {
  let s = 0
  try {
    for (let i = 0; i < n; i++) s += i
  } catch {
    s = -1
  }
  return s
}
console.log('try', guarded(5000))

// A generator and an async function: their loops compile; a yield or an await leaves for the interpreter.
function* evens(n) {
  let s = 0
  for (let i = 0; i < n; i++) s += i
  for (let i = 0; i < n; i += 2) yield s + i
}
let sum = 0
for (const v of evens(3000)) sum += v
console.log('generator', sum)
async function waits(n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    s += i
    if (i % 1000 === 999) await null
  }
  return s
}
console.log('async', await waits(5000))

// More arguments than parameters: the loop reads only the parameters, and a frame with another count of arguments has its
// variables at other places: the guard keeps it out.
function extra(n) {
  console.log('extra starts')
  let s = 0
  for (let i = 0; i < n; i++) s += i
  return s + arguments.length
}
console.log('extra', extra(2000, 'b', 'c'), extra(3000))

// An exit where a value is a number on one path and an array on the other: no exit can give it, and running the loop
// again from its entry would throw away its iterations: the loop stays in the interpreter.
function rerun(a, n) {
  console.log('rerun starts')
  let s = 0
  for (let i = 0; i < n; i++) {
    let v = 1
    if (i & 1) v = a
    s += i
    if (i === n - 5) s += String(v).length
  }
  return s
}
console.log('rerun', rerun([7], 2000))

// Each iteration's closure keeps its own binding of i (close_loc): the interpreter makes them.
function bindings(n) {
  const fns = []
  for (let i = 0; i < n; i++) {
    if (i % 1000 === 0) fns.push(() => i)
  }
  return fns.map((f) => f()).join(',')
}
console.log('bindings', bindings(3000))

// A loop whose head is the first op of the code of a function: a value that lives into it (here the constant 1000,
// read only at the head) keeps its register through the loop.
function doubling(a) {
  while (a[0] < 1000) {
    const x = a[1] * 3 + 7
    a[0] = a[0] * 2 + x
  }
}
let doubled = 0
for (let k = 0; k < 20; k++) {
  const a = new Float64Array([k, k + 1])
  doubling(a)
  doubled += a[0] + String(k).length
}
console.log('doubling', doubled)

// Frames with 3 and 1 arguments: the locals sit at other places, and here all hold numbers, so only the guard on the
// count of arguments keeps the code of one out of the other.
function shifted(n) {
  String(n)
  let a = 1
  let b = 2
  let c = 3
  for (let i = 0; i < n; i++) {
    a += b * 0.25
    b += c * 0.5
    c += 1
  }
  return a + b + c
}
console.log('shifted', shifted(2000, 7, 8), shifted(4000))

// A read of a value outside the subset (a Map) on a rare path leaves there: the rest of the loop compiles.
function keep(n) {
  console.log('keep starts')
  const m = new Map()
  let seen = null
  let s = 0
  for (let i = 0; i < n; i++) {
    s += i
    if (i === n - 3) seen = m
  }
  return `${s} ${seen === m}`
}
console.log('keep', keep(3000))

// A captured variable that the loop writes an array to: the exit leaves the new array in the frame, where the
// closure and the code after the loop read it.
function swapped(n) {
  const ox = new Float64Array(2)
  const oy = new Float64Array(2)
  let a = ox
  const peek = () => a
  for (let i = 0; i < n; i++) {
    if (i & 1) a = ox
    else a = oy
  }
  return `${a === ox} ${a === oy} ${peek() === a}`
}
console.log('swapped', swapped(20000), swapped(20001))
