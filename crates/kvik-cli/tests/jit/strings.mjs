// Read-only strings: length and charCodeAt in compiled code, for flat strings of 8-bit or 16-bit code units.

// The renderer's writeAscii, with room inlined: its buffer grows in the interpreter.
function room(out, extra) {
  if (out.length + extra > out.bytes.length) {
    const grown = new Uint8Array((out.length + extra) * 2)
    grown.set(out.bytes.subarray(0, out.length))
    out.bytes = grown
  }
}
function writeAscii(out, value) {
  room(out, value.length)
  const bytes = out.bytes
  let length = out.length
  for (let index = 0; index < value.length; index++) bytes[length++] = value.charCodeAt(index)
  out.length = length
}
const out = { bytes: new Uint8Array(64), length: 0 }
for (let k = 0; k < 40; k++) writeAscii(out, k % 2 ? "\x1b[38;2;" : "m")
writeAscii(out, "hé€")
console.log(out.length, out.bytes.length, Array.from(out.bytes.subarray(0, 24)).join(","))

// The index: truncated, 0 for NaN or none, NaN past either end or for an infinity.
function at(s, i) { let c = 0; for (let k = 0; k < 2; k++) c = s.charCodeAt(i); return c }
function first(s) { let c = 0; for (let k = 0; k < 2; k++) c = s.charCodeAt(); return c }
const indexes = [0, 1, 2.9, -0.5, -0, -1, 3, NaN, Infinity, -Infinity, 2 ** 40, -(2 ** 40), 2 ** 64]
console.log(indexes.map((i) => at("abc", i)).join(" "), first("xyz"), first(""))
console.log(indexes.map((i) => at("€é𝄞", i)).join(" "))

// A string of the other width, a rope, a slice, and a number fail the guard or read their own code units.
function sum(s) { let t = 0; for (let i = 0; i < s.length; i++) t += s.charCodeAt(i) * (i + 1); return t }
const long = "abcdefghij".repeat(60)
const kinds = ["hello", "hello", "h€llo", long + long, long.slice(7), "é", 12, "", "hello"]
console.log(kinds.map((s) => (typeof s === "string" ? sum(s) : "n")).join(" "))
let many = 0
for (let k = 0; k < 300; k++) many += sum(k % 2 ? "h€llo" : "€")
console.log(many)

// Compiled for 16-bit code units (a surrogate pair too), and for a slice of a long string.
function wide(s) { let t = 0; for (let i = 0; i < s.length; i++) t += s.charCodeAt(i) * (i + 1); return t }
const sliced = "xyz".repeat(700).slice(3)
function slices(s) { let t = 0; for (let i = 0; i < s.length; i += 97) t += s.charCodeAt(i) + i; return t }
console.log(wide("€é𝄞"), wide("€é𝄞"), wide("ab"), slices(sliced), slices(sliced), slices("xyz"))

// A captured string and a string field.
let label = "tui"
function codes(n) { let t = 0; for (let i = 0; i < n; i++) t += label.charCodeAt(i % label.length); return t }
const box = { name: "frame" }
function fieldCodes(o) { let t = 0; for (let i = 0; i < o.name.length; i++) t += o.name.charCodeAt(i); return t }
const seen = [codes(5), codes(5)]
label = "€uro"
seen.push(codes(5), fieldCodes(box), fieldCodes(box))
box.name = "x"
seen.push(fieldCodes(box))
console.log(seen.join(" "))

// A replaced charCodeAt runs in the interpreter.
function plain(s) { let t = 0; for (let i = 0; i < s.length; i++) t += s.charCodeAt(i); return t }
const before = [plain("ab"), plain("ab")]
const builtin = String.prototype.charCodeAt
String.prototype.charCodeAt = function () { return 1 }
before.push(plain("ab"))
String.prototype.charCodeAt = builtin
before.push(plain("ab"))
console.log(before.join(" "))

// A string is true when it is not empty: !s, if (s), and s ? a : b.
function truthy(s) { let t = 0; for (let i = 0; i < 2; i++) { t += (!s) | 0; if (s) t += 2; t += s ? 4 : 0 } return t }
console.log(truthy(""), truthy(""), truthy("a"), truthy("€"))
