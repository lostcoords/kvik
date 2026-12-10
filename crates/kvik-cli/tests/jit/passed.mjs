// Functions passed as arguments and read from fields: compiled code inlines them, with a guard on their code.

// An argument: the same function, another one, a value that is not a function, and no argument.
function sum(n, f) { let s = 0; for (let i = 0; i < n; i++) s += f(i); return s }
const square = (x) => x * x
for (let k = 0; k < 3; k++) console.log(sum(10, square))
console.log(sum(10, (x) => x + 1))
for (const bad of [[5, 7], [5]]) {
  try { sum(...bad) } catch (e) { console.log(e.name) }
}

// A missing argument, where the stack of the caller still holds the function of the call before.
function stale(f) { const a = sum(4, f); return sum(4) + a }
for (let k = 0; k < 3; k++) {
  try { console.log(stale(square)) } catch (e) { console.log(e.name) }
}

// Its captured variable changes between calls; it goes through an inlined callee too.
let scale = 2
const scaled = (x) => x * scale
function apply(f, x) { return f(x) + 1 }
function through(n, f) { let s = 0; for (let i = 0; i < n; i++) s += apply(f, i); return s }
for (let k = 0; k < 3; k++) { scale = k; console.log(through(10, scaled)) }

// A method from a field and from a field of a field, with its default parameters.
function level(v, t = 0.5) { return Math.floor(v / 8 + t) }
const styles = { count: 0, level }
const frame = { styles, time: 1500 }
function draw(frame, n) {
  const styles = frame.styles
  let s = 0
  for (let i = 0; i < n; i++) {
    s += styles.level(i * 3) + frame.styles.level(i, 0.25)
    styles.count++
  }
  return s
}
for (let k = 0; k < 3; k++) console.log(draw(frame, 20), styles.count)

// A method that reads `this`: the receiver, whose fields the code reads.
const box = { limit: 7, pick(x) { return x > 30 ? this.limit : x } }
function picks(o, n) { let s = 0; for (let i = 0; i < n; i++) s += o.pick(i); return s }
for (let k = 0; k < 3; k++) console.log(picks(box, 20), picks(box, 40))

// It leaves for the interpreter on a rare path, before it reads `this`: the interpreter gets the receiver.
const rare = { limit: 9, pick(x) { if (x > 30) { const t = Array.of(x).length; return this.limit + t } return x + this.limit } }
function picksRare(o, n) { let s = 0; for (let i = 0; i < n; i++) s += o.pick(i); return s }
for (let k = 0; k < 3; k++) console.log(picksRare(rare, 20), picksRare(rare, 40))

// The same, called in tail position, under one more inlined function: three frames go on in the interpreter.
function pickTail(o, x) { return o.pick(x) }
function picksTail(o, n) { let s = 0; for (let i = 0; i < n; i++) s += pickTail(o, i); return s }
const tail = { limit: 4, pick(x) { if (x > 30) { const t = Array.of(x).length; return this.limit + t } return x + this.limit } }
for (let k = 0; k < 3; k++) console.log(picksTail(tail, 20), picksTail(tail, 40))

// The method changes to one that reads `this`: the guard sees another function.
styles.level = function (v) { return this.count + v }
console.log(draw(frame, 3), styles.count)

// A block's const, which differs between the paths after the block, is read by no path after it: an exit after a
// store gives it no value.
function block(a, n) {
  let s = 0
  for (let i = 0; i < n; i++) {
    a[i & 7] = i
    if (i & 1) {
      const t = i * 2
      s += t
    }
    if (i === 30) s += Array.of(i).length
  }
  return s
}
const store = new Float64Array(8)
for (let k = 0; k < 3; k++) console.log(block(store, 20), block(store, 40), store[3])

// A variable that differs between paths and that a later exit still reads: no exit after the store can give it.
function live(a, n) {
  let v
  if (n > 5) v = 1
  a[0] = n
  if (n > 100) return String(v)
  return n
}
for (let k = 0; k < 3; k++) console.log(live(store, 3), live(store, 9), live(store, 200))
