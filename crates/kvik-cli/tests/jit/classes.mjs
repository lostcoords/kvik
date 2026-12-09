// Each typed-array class, through compiled stores, loads, and fill: the conversions of the edge values (ToUint8Clamp
// rounds ties to even; ToInt8, ToUint16, ToUint32 wrap), Uint32 elements above 2^31, and indexes past the end.
const values = [-1, -0, 0.5, 1.5, 2.5, 3.5, 254.5, 255.5, 256, 257, -0.5, 127.5, 128, -129, 32767.5, 32768, 65535.5,
  65536, 2 ** 31, 2 ** 31 + 0.5, 2 ** 32 + 5, -(2 ** 31) - 1, 0x80000000, 0xffffffff, 1e21, -1e21, NaN, Infinity,
  -Infinity, 5e-324]
const classes = [Uint8Array, Int8Array, Uint16Array, Int16Array, Uint32Array, Int32Array, Uint8ClampedArray,
  Float32Array, Float64Array]

// Fresh functions for each class: compiled code serves the class that it was compiled for.
const source = `[
  function put(a, v, n) { for (let i = 0; i < n; i++) a[i] = v; return a[0] ?? -1 },
  function get(a, i) { let s = 0; for (let k = 0; k < 1; k++) s = a[i] ?? -7; return s },
  function fill(a, v) { for (let k = 0; k < 1; k++) a.fill(v); return a[1] ?? -1 },
  function putAt(a, i, v) { for (let k = 0; k < 1; k++) a[i] = v; return 0 },
]`
// The indexes that are not an element: a read gives undefined, a store does nothing.
const indexes = [-1, -0, 0, 3, 4, 0.5, 1.5, 2 ** 31, 2 ** 32, 2 ** 32 + 1, 2 ** 53 + 2, 1e300, NaN, Infinity, -Infinity]

for (const C of classes) {
  const [put, get, fill, putAt] = (0, eval)(source)
  const a = new C(4)
  const stored = []
  const filled = []
  const read = []
  for (const v of values) stored.push(put(a, v, 4))
  for (const v of values) filled.push(fill(a, v))
  a.set([1, 2, 3, 4])
  for (const i of indexes) read.push(get(a, i))
  const at = []
  for (const i of indexes) {
    a.fill(9)
    putAt(a, i, 7)
    at.push(a.join(" "))
  }
  console.log(C.name, stored.join(), "|", filled.join(), "|", read.join(), "|", at.join())
}
