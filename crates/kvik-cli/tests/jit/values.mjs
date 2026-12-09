// Values that the first front end got wrong: a write to a local that the stack still reads, a comparison that meets
// another value at a join, and two sources of one array.
function postInc(n) { let s = 0, x = 0; for (let i = 0; i < n; i++) s += x++; return s; }
postInc(4); postInc(4); console.log(postInc(4));
function assignInside(n) { let s = 0, x = 1; for (let i = 0; i < n; i++) s += x + (x = 5); return s; }
assignInside(1); assignInside(1); console.log(assignInside(1));
function store(a, n) { let k = 0; for (let i = 0; i < n; i++) a[k++] = i + 10; return k; }
const s = new Float64Array(4); store(s, 2); store(s, 2); s.fill(0); store(s, 2); console.log(s.join());
function or(a, b, c, d) { let r = 0; for (let i = 0; i < 1; i++) if (a < b || c < d) r = 1; return r; }
or(0, 1, 0, 1); or(0, 1, 0, 1); console.log(or(1, 0, 0, 1));
const buf = new Float64Array(2);
function copy(a) { for (let i = 0; i < 2; i++) a[i] = (buf[i] ?? 0) + 1; return 0; }
copy(buf); copy(buf); buf.fill(0); const other = new Float64Array(2); copy(other);
console.log(buf.join(), other.join());
// A boolean that the caller passes as a constant, then the inlined callee writes: branches on it must not fold.
function g(b, x) { b = x > 0; x = x + 1; if (b) return x; return -x; }
function knownArg(x) { let s = 0; for (let i = 0; i < 3; i++) s += g(true, x); return s; }
console.log(knownArg(5), knownArg(-5), knownArg(-5));
function h(b, x) { let n = 0; while (b) { n++; b = n < x; } return n; }
function knownLoop(x) { let s = 0; for (let i = 0; i < 2; i++) s += h(true, x); return s; }
console.log(knownLoop(3), knownLoop(3), knownLoop(3));
// Two paths know two values of one variable: after they join, it holds either.
function knownJoin(x) { let s = 0; for (let i = 0; i < 1; i++) { let b = true; if (x > 0) b = false; s = b ? 1 : 2 } return s }
console.log(knownJoin(1), knownJoin(1), knownJoin(-1))
