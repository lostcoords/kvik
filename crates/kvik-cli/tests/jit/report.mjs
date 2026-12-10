// A hot function that compiles, a hot generator, which does not, and a hot loop at the top level, which runs once.
function add(a, b) {
  let s = 0
  for (let i = 0; i < 100; i++) s += a * i + b
  return s
}
function* numbers(n) {
  for (let i = 0; i < n; i++) yield i
}
let total = 0
for (let i = 0; i < 20000; i++) {
  total += add(i, 2)
  for (const n of numbers(20)) total += n
}
for (let i = 0; i < 3e6; i++) total += i & 3
// Two functions on one line are two rows.
const pair = [function* () { for (let i = 0; i < 1e6; i++) yield i }, function* () { for (let i = 0; i < 1e6; i++) yield 1 }]
for (const make of pair) for (const n of make()) total += n
console.log(total, process.execArgv)
