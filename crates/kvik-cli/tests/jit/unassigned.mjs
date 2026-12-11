// A boolean local is returned as a boolean; a local read while it holds undefined leaves for the interpreter.
function flag(n) { let b = true; for (let i = 0; i < n; i++) {} return b; }
flag(1); flag(1); console.log(flag(1));
function last(a, n) { var x; for (let i = 0; i < n; i++) x = a[i] ?? 0; return x; }
const a = new Float64Array(2).fill(7); last(a, 2); last(a, 2); console.log(last(a, 0));
