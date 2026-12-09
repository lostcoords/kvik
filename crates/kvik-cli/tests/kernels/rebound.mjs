// A captured function replaced by another one at the same address: the guard compares bytecode, not the address.
let h = (x) => x + 1;
function sum(n) { let s = 0; for (let i = 0; i < n; i++) s += h(i); return s; }
sum(3); sum(3);
h = null; h = (x) => x * 100;
console.log(sum(3));
