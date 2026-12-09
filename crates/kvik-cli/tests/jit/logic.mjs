// `!`, `== null`, and `=== null`: !(a < b) is not a >= b when an operand is NaN, so a negated comparison keeps its
// own form in branches and in values.
function branch(a, b) { let s = 0; for (let i = 0; i < 1; i++) { if (!(a < b)) s += 1; if (!(a >= b)) s += 10; if (!!(a < b)) s += 100; if (!(a < b) || !(b < a)) s += 1000 } return s }
function value(a, b) { let s = 0; for (let i = 0; i < 1; i++) s = (!(a < b)) * 2 + (!a) * 4 + (!!b) * 8; return s }
function nullish(a) { let s = 0; for (let i = 0; i < 1; i++) s = a == null ? 1 : 2; return s }
const xs = [[1, 2], [2, 1], [1, 1], [NaN, 1], [1, NaN], [0, -0], [-0, 0], [NaN, NaN]]
const out = []
for (let r = 0; r < 3; r++) for (const [a, b] of xs) out.push(branch(a, b), value(a, b), nullish(a))
console.log(out.join())
function kinds(a) { let s = 0; for (let i = 0; i < 1; i++) s = (a === null) * 1 + (a == null) * 2 + (null == undefined) * 4 + (null === undefined) * 8 + (!null) * 16; return s }
console.log(kinds(1), kinds(1), kinds(undefined))
