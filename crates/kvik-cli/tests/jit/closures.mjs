// Closures that a function makes and only calls are inlined, with their reads and writes of the variables of their maker.
const f64 = new Float64Array([1.5, 2.5, 3.5])

function hash(x, y) {
  return (x * 31 + y * 17) % 97
}

// Reads of a parameter and of a module function, as tui's radar example does.
function noise(x, wrap) {
  const at = (c) => (wrap > 0 ? hash(c % wrap, c) : hash(c, c))
  return at(x) + at(x + 1) * 2
}

// Writes: a counter that the closure adds to.
function count(n) {
  let s = 0
  const add = (d) => {
    s += d
  }
  for (let i = 0; i < n; i++) add(i)
  return s
}

// A value of the variable read before the closure writes it keeps the old value: `s + bump()` reads s first.
function order(x) {
  let s = x
  const bump = () => {
    s += 10
    return s
  }
  return s + bump() + s
}

// A write on one path of the closure, while its maker holds the value that it read before the call: found by the fuzzer.
function branch(p, c) {
  let v = p
  const k = (u) => (c > u ? -1 : v--) + u
  for (let i = 0; i < 3; i++) v -= 7 ^ Math.max(k(1), k(2))
  return v
}

// A write followed by a read of the variable (set_loc, set_var_ref, which a var gives and a let does not), in the maker
// and in a closure: the value read keeps it when another closure writes the variable next.
function assigned(x) {
  var v = x
  var j = () => {
    v += 100
    return 0
  }
  var k = (u) => {
    v = u
    return v + j()
  }
  var first = k(x + 1)
  v = x + 2
  var second = v + j()
  return first * 1000 + second
}

// A closure passed to an inlined function, whose parameter holds the variable of the maker that the closure writes.
function apply(g, v) {
  return g() + v
}
function passed(x) {
  let s = x
  const bump = () => {
    s *= 2
    return s
  }
  return apply(bump, s) + s
}

// An inlined function whose parameter only its closure writes: the variable of the caller that it was given keeps its
// value.
function maker(p) {
  const inc = () => {
    p += 1
  }
  inc()
  return p
}
function caller(x) {
  const q = x
  const r = maker(q)
  return q * 100 + r
}

// Nested closures: the inner one reads a variable of the outer function.
function nested(x) {
  const k = x + 1
  const outer = (y) => {
    const inner = (z) => z * k
    return inner(y) + inner(1)
  }
  return outer(x)
}

// A closure that calls itself goes deeper than the inlining depth: the code leaves there.
function deep(n) {
  const down = (m) => (m <= 0 ? 0 : 1 + down(m - 1))
  return down(n)
}

// An exit while the closure is in a variable: the interpreter takes a closure made again, with its name and the
// variables that the code wrote, and two variables that held it hold one object.
function exits(a, i) {
  let total = 1
  const grow = (d) => {
    total += d
    return total
  }
  const same = grow
  grow(2)
  const v = a[i]
  if (v === undefined) return grow.name.length * 1000 + (same === grow ? 100 : 0) + grow(1)
  return v + grow(3)
}

// Escapes stay in the interpreter: a returned closure, one in a field, one given to native code.
function escapes(n) {
  const f = () => n
  return f
}
function field(n) {
  const o = { f: () => n }
  return o.f()
}
function native(n) {
  return [1, 2, 3].map((v) => v * n)[2]
}

// A write on one path of the closure to a variable of its maker that the maker knows: true, an object, undefined.
function flag(c) {
  let s = true
  const k = (p) => {
    if (p) s = false
  }
  k(c)
  return s ? 10 : 20
}
const one = { v: 1 }
const two = { v: 2 }
function swap(c) {
  let s = one
  const k = (p) => {
    if (p) s = two
  }
  k(c)
  return s.v
}
function unset(c) {
  let s = 1
  const k = (p) => {
    if (p) s = undefined
  }
  k(c)
  return s === undefined ? 100 : s
}

// A read in a loop of the closure, before its write there, sees the value that the write gave on the last pass: a
// known boolean, and a number written to a boolean.
function loopy(n) {
  let s = true
  let t = 0
  const k = (m) => {
    for (let i = 0; i < m; i++) {
      if (s) t += 1
      s = false
    }
  }
  k(n)
  return t
}
function retyped(n) {
  let s = false
  let t = false
  const k = (m) => {
    for (let i = 0; i < m; i++) {
      t = s
      s = 5
    }
  }
  k(n)
  return t
}

// The same through a closure that the closure makes and calls.
function inner(n) {
  let s = true
  let t = 0
  const k = (m) => {
    const w = () => {
      s = false
    }
    for (let i = 0; i < m; i++) {
      if (s) t += 1
      w()
    }
  }
  k(n)
  return t
}

// A loop of another frame reads a known boolean of the maker that a sibling closure, called later in the loop, writes:
// in a closure, and in an inlined function that takes both closures.
function sibling(n) {
  let s = true
  let t = 0
  const k = () => {
    s = false
  }
  const j = (m) => {
    for (let i = 0; i < m; i++) {
      if (s) t += 1
      k()
    }
  }
  j(n)
  return t
}
function both(read, write, m) {
  let t = 0
  for (let i = 0; i < m; i++) {
    t += read()
    write()
  }
  return t
}
function handed(n) {
  let s = true
  return both(
    () => (s ? 1 : 0),
    () => {
      s = false
    },
    n,
  )
}

// A closure that a closure makes, stored in a variable of the outer maker, outlives the frame of the closure.
function stored(x) {
  let s = () => 0
  const k = (y) => {
    s = () => x + y
  }
  k(x * 2)
  return s()
}

const seen = []
for (let k = 0; k < 4; k++) {
  seen.push([
    noise(k, 5),
    noise(k, 0),
    count(k + 3),
    order(k),
    branch(k + 10, k),
    branch(k, 5),
    assigned(k),
    passed(k + 1),
    caller(k),
    nested(k),
    deep(k + 2),
    deep(12),
    exits(f64, 1),
    exits(f64, 7),
    escapes(k)(),
    field(k),
    native(k),
    flag(k & 1),
    swap(k & 1),
    unset(k & 1),
    loopy(k),
    retyped(k),
    inner(k),
    sibling(k),
    handed(k),
    stored(k),
  ])
}
for (const line of seen) console.log(line.join(' '))

// A hot loop at the top level that makes and calls a closure compiles by itself.
let sum = 0
for (let i = 0; i < 300; i++) {
  const twice = (v) => v * 2 + i
  sum += twice(i)
}
console.log(sum)
