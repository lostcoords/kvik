// The JIT review (the expected text is the one of the interpreter: Node quiets a signaling NaN, QuickJS keeps it): a value read after a helper call at the start of its range keeps its register, a loop counter
// survives a call before the loop, and min returns the first NaN with its bits (a signaling NaN stays signaling).
function callKeep(a, b) { const s = Math.sin(b); return s + a; }
function callLoop(a, b) { let s = Math.exp(b); for (let i = 0; i < 3; i++) s += a; return s; }
const f64 = new Float64Array(2);
const bits = new Uint32Array(f64.buffer);
function minNaN(a, b) { f64[1] = Math.min(f64[0] ?? 0, a + b); return 0; }
for (let i = 0; i < 3; i++) {
  console.log(callKeep(999999.5, 0.25), callLoop(1.5, 0.5));
  bits[0] = 1; bits[1] = 0x7ff00000; // f64[0]: a signaling NaN
  minNaN(1, 2);
  console.log(bits[3].toString(16), bits[2]);
}
