// A typed array on an immutable buffer: the interpreter ignores a store and fill throws, so compiled code that writes
// does not take it. Node 26 lacks transferToImmutable: the expected text is the one of the interpreter.
function store(a, n) { for (let i = 0; i < n; i++) a[i] = 7; return a[0] ?? -1 }
function fill(a) { for (let i = 0; i < 1; i++) a.fill(9); return a[0] ?? -1 }
const m = new Float64Array(2)
store(m, 2); store(m, 2); fill(m); fill(m)
const frozen = new Float64Array(new Float64Array([1, 2]).buffer.transferToImmutable())
try { console.log("store", store(frozen, 2), frozen.join()) } catch (e) { console.log("store threw", e.name, frozen.join()) }
try { console.log("fill", fill(frozen), frozen.join()) } catch (e) { console.log("fill threw", e.name, frozen.join()) }
