const point = { x: 1.5 }
function f(p, n) { let s = 0; for (let i = 0; i < n; i++) s += p.x; return s }
f(point, 4); f(point, 4)
console.log(f(point, 4))
point.x = 2
console.log(f(point, 4))
