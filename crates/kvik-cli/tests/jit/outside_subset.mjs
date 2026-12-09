// Strings are outside the subset: the function stays in the interpreter, and follows the object it reads.
const point = { x: 1.5, label: "p" }
function f(p, n) { let s = ""; for (let i = 0; i < n; i++) s += p.label + p.x; return s }
f(point, 4); f(point, 4)
console.log(f(point, 4))
point.x = 2
console.log(f(point, 4))
