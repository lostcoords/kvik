// Reads of plain arrays (number[]): a number element is read in compiled code; anything else bails, and the
// interpreter runs the call from the start, which is exact because such code writes nothing.
const mask = []
for (let i = 0; i < 16; i++) mask.push(i % 3 === 0 ? 1.5 : i)
function land(i) { let s = 0; for (let k = 0; k < 4; k++) s += (mask[i + k] ?? 0) * 2; return s }
function bare(a, i) { let s = 0; for (let k = 0; k < 2; k++) s += a[i + k]; return s }
const mixed = [1, 2, "x", 4, undefined, null]
function overMixed(i) { let s = 0; for (let k = 0; k < 1; k++) s += mixed[i] ?? 7; return s }

const out = []
for (let r = 0; r < 3; r++)
  out.push(land(0), land(14), land(-1), land(1.5), bare(mask, 0), bare(mask, 15), bare([1, 2, 3], 1), overMixed(0),
    overMixed(2), overMixed(4), overMixed(5), overMixed(9))
console.log(out.join())

// Past the end, the prototype chain answers: an index there bails rather than taking the default.
Array.prototype[20] = 5
console.log(land(18), bare(mask, 20))
delete Array.prototype[20]

// The array changes after the code compiled: it grows, or it gets a hole and leaves its fast form.
mask.push(100)
console.log(land(13))
const holey = [1, 2, 3, 4]
bare(holey, 0); bare(holey, 0)
holey[10] = 9
console.log(bare(holey, 0), bare(holey, 3))

// A read that bails after a write would write twice in the interpreter: such code stays in the interpreter.
function writes(a, t) { let s = 0; for (let k = 0; k < 1; k++) { t[0] = (t[0] ?? 0) + 1; s += a[k] ?? 0 } return s }
const t = new Float64Array(1)
writes([1], t); writes([1], t); writes(["x"], t)
console.log(t[0])
