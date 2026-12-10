// String constants, string equality, and the paths of a terminal renderer: what tui's row and setStyle do.

const out = { bytes: new Uint8Array(1 << 16), length: 0 }
function room(o, more) {
  if (o.length + more <= o.bytes.length) return
  const grown = new Uint8Array(Math.max(o.bytes.length * 2, o.length + more))
  grown.set(o.bytes.subarray(0, o.length))
  o.bytes = grown
}
function ascii(o, text) {
  room(o, text.length)
  for (let i = 0; i < text.length; i++) o.bytes[o.length++] = text.charCodeAt(i)
}
const sum = (o) => { let s = 0; for (let i = 0; i < o.length; i++) s = (s * 31 + o.bytes[i]) >>> 0; return s }

// Constants, empty and wide ones too, written by an inlined function; an exit after the writes.
function line(o, n) {
  for (let i = 0; i < n; i++) {
    if (i & 1) ascii(o, "\x1b[38;2;")
    else ascii(o, ";")
    ascii(o, "")
    ascii(o, "é→")
    if (i === 33) ascii(o, String(i))
  }
  return o.length
}
for (let k = 0; k < 3; k++) { out.length = 0; console.log(line(out, 40), sum(out)) }

// Equality of strings: a captured one against constants, which may change between calls, and two parameters.
let colors = "truecolor"
function mode(n) {
  let s = 0
  for (let i = 0; i < n; i++) s += colors === "truecolor" ? 1 : colors !== "none" ? 2 : 3
  return s
}
for (const next of ["truecolor", "truecolor", "16", "none", "truecolor"]) { colors = next; console.log(mode(10)) }
function same(a, b, n) { let s = 0; for (let i = 0; i < n; i++) s += a === b ? 1 : a == "x" ? 2 : 0; return s }
for (const [a, b] of [["x", "x"], ["x", "x"], ["x", "y"], ["y", "y"], ["ab", "a" + "b"]]) console.log(same(a, b, 5))
function kinds(a, n) { let s = 0; for (let i = 0; i < n; i++) s += a === 1 ? 1 : a !== 2 ? 2 : 3; return s }
for (let k = 0; k < 3; k++) console.log(kinds("1", 4))

// An equal string made anew at each call holds the pin of the compared one: the code stays.
function spaced(c, n) { let s = 0; for (let i = 0; i < n; i++) s += c === " " ? 2 : 1; return s }
let spaces = 0
for (let k = 0; k < 600; k++) spaces += spaced(String.fromCharCode(32 + (k === 599 ? 1 : 0)), 4)
console.log(spaces)

// A string from a plain array of strings, its length, and a string written to a captured variable: on a rare path.
const clusters = ["á", "🙂"]
let link = ""
function cells(o, chars, n) {
  for (let i = 0; i < n; i++) {
    const c = chars[i % chars.length]
    if (c >= 1000) {
      const text = clusters[c - 1000] ?? " "
      for (let j = 0; j < text.length; j++) o.bytes[o.length++] = text.charCodeAt(j) & 0xff
      link = "x"
    } else {
      o.bytes[o.length++] = c
    }
    if (n > 1000) link = "y"
  }
  return o.length
}
for (let k = 0; k < 3; k++) { out.length = 0; console.log(cells(out, [65, 66, 67], 30), cells(out, [65, 1000, 1001], 30), link, sum(out)) }

// Six levels of calls, with a small bounds check as the last: inlined past the depth of large functions.
function d5(o) { ascii(o, "5") }
function d4(o) { d5(o) }
function d3(o) { d4(o) }
function d2(o) { d3(o) }
function deep(o, n) { for (let i = 0; i < n; i++) d2(o); return o.length }
for (let k = 0; k < 3; k++) { out.length = 0; console.log(deep(out, 20), sum(out)) }

// A callee that leaves on each of its paths: the rest of the caller's path after the call is dead.
function never(x) { if (x > 40) return Array.of(x).length; return Array.of(x, x).length }
function rare(n) { let s = 0; for (let i = 0; i < n; i++) { const v = i === 30 ? never(i) : i > 3; s += v ? i : 1 } return s }
for (let k = 0; k < 3; k++) console.log(rare(50))

// More than 32 strings in one function.
function many(o, n) {
  for (let i = 0; i < n; i++) {
    ascii(o, "a0"); ascii(o, "a1"); ascii(o, "a2"); ascii(o, "a3"); ascii(o, "a4"); ascii(o, "a5"); ascii(o, "a6")
    ascii(o, "a7"); ascii(o, "a8"); ascii(o, "a9"); ascii(o, "b0"); ascii(o, "b1"); ascii(o, "b2"); ascii(o, "b3")
    ascii(o, "b4"); ascii(o, "b5"); ascii(o, "b6"); ascii(o, "b7"); ascii(o, "b8"); ascii(o, "b9"); ascii(o, "c0")
    ascii(o, "c1"); ascii(o, "c2"); ascii(o, "c3"); ascii(o, "c4"); ascii(o, "c5"); ascii(o, "c6"); ascii(o, "c7")
    ascii(o, "c8"); ascii(o, "c9"); ascii(o, "d0"); ascii(o, "d1"); ascii(o, "d2"); ascii(o, "d3"); ascii(o, "d4")
  }
  return o.length
}
for (let k = 0; k < 3; k++) { out.length = 0; console.log(many(out, 5), sum(out)) }
