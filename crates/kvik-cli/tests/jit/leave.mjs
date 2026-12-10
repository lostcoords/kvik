// A bail where compiled code meets an operation outside the subset on a path that may not run. The renderer of tui:
// room() grows the buffer with `new Uint8Array`, which compiled code leaves for the interpreter.
function room(out, more) {
  if (out.length + more <= out.bytes.length) return
  const grown = new Uint8Array(Math.max(out.bytes.length * 2, out.length + more))
  grown.set(out.bytes.subarray(0, out.length))
  out.bytes = grown
}
function writeNumber(out, value) {
  room(out, 10)
  const bytes = out.bytes
  if (value === 0) { bytes[out.length++] = 0x30; return }
  let divisor = 1
  while (divisor * 10 <= value) divisor *= 10
  let length = out.length
  while (divisor > 0) { bytes[length++] = 0x30 + (((value / divisor) | 0) % 10); divisor = (divisor / 10) | 0 }
  out.length = length
}
const out = { bytes: new Uint8Array(16), length: 0 }
for (let i = 0; i < 40; i++) writeNumber(out, i * 37)
console.log(out.length, out.bytes.length, String.fromCharCode(...out.bytes.subarray(0, 40)))

// An exit after a store: the interpreter goes on from the exit, so it stores once.
function storeThenLeave(t, n) { for (let i = 0; i < 1; i++) { t[0] = (t[0] ?? 0) + 1; if (n > 5) return Array.of(n).length } return 0 }
const counts = new Float64Array(1)
storeThenLeave(counts, 1); storeThenLeave(counts, 1); storeThenLeave(counts, 9)
console.log(counts[0])

// An operation outside the subset on the path that always runs is no bail: the function stays in the interpreter.
function always(x) { let s = 0; for (let i = 0; i < 2; i++) s += x; return Array.of(s).length }
console.log(always(1), always(2))

// An exit whose frame holds a value that the interpreter cannot take (v is an array on one path, a number on the
// other) runs the call again from the start: after a store, that would store twice, so the code stays in the interpreter.
function mixedThenLeave(t, a, n) { t[0] = (t[0] ?? 0) + 1; let v = n; if (n > 5) v = a; if (n > 7) return Array.of(n).length + (v === a); return 0 }
const marks = new Float64Array(1)
mixedThenLeave(marks, marks, 1); mixedThenLeave(marks, marks, 1); mixedThenLeave(marks, marks, 9)
console.log(marks[0])
