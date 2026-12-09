function copy(a, b) { for (let i = 0; i < 4; i++) a[i] = (b[i] ?? 0) + 1; return 0 }
const x = new Float64Array([1, 2, 3, 4])
const y = new Float64Array([10, 20, 30, 40])
copy(x, x); copy(x, x); copy(x, x)
copy(x, y)
console.log(Array.from(x).join(","), Array.from(y).join(","))

const a = new Float64Array(4)
const b = new Float64Array(4).fill(5)
let ca = a
let cb = a
function copyCaptured() { for (let i = 0; i < 4; i++) ca[i] = (cb[i] ?? 0) + 1; return 0 }
copyCaptured(); copyCaptured(); copyCaptured()
cb = b
copyCaptured()
console.log(Array.from(a).join(","), Array.from(b).join(","))
