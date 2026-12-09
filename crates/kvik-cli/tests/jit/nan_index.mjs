// "NaN" is a canonical numeric index: a typed array ignores it, as the JIT does (patches/0002-typed-array-nan-index.patch).
const a = new Float64Array(2)
a[NaN] = 5; a["NaN"] = 6; a["-NaN"] = 7; a["nan"] = 8; a[-NaN] = 9
let defined
try { Object.defineProperty(a, "NaN", { value: 1 }); defined = "defined" } catch (e) { defined = e.name }
console.log(a[NaN], a["NaN"], a["-NaN"], a["nan"], "NaN" in a, "-NaN" in a, delete a.NaN, defined)
console.log(Object.keys(a).join(), Reflect.set(a, "NaN", 1), Reflect.has(a, "NaN"), Object.getOwnPropertyDescriptor(a, "NaN"))
const o = {}; o[NaN] = 1; console.log(Object.keys(o).join(), o.NaN)
function store(a, x) { for (let i = 0; i < 2; i++) a[x] = i + 1; return a[x] ?? -1 }
const b = new Int32Array(2)
console.log(store(b, 0), store(b, 0), store(b, NaN), Object.keys(b).join())
