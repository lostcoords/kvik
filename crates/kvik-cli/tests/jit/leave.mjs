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

// A bail after a store would store twice in the interpreter: code where one can follow the other stays there.
function storeThenLeave(t, n) { for (let i = 0; i < 1; i++) { t[0] = (t[0] ?? 0) + 1; if (n > 5) return [n].length } return 0 }
const counts = new Float64Array(1)
storeThenLeave(counts, 1); storeThenLeave(counts, 1); storeThenLeave(counts, 9)
console.log(counts[0])

// An operation outside the subset on the path that always runs is no bail: the function stays in the interpreter.
function always(x) { let s = 0; for (let i = 0; i < 2; i++) s += x; return [s].length }
console.log(always(1), always(2))
