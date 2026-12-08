// Depth limits, line breaking, and circular references of console.log.
const deep = { l1: { l2: { l3: { l4: { l5: 1 } } } }, arr: [[[[[1]]]]] };
console.log(deep);
const circular = { name: "c", list: [1] };
circular.self = circular;
circular.list.push(circular);
console.log(circular);
console.log({ a: "x".repeat(30), b: "y".repeat(30), c: "z".repeat(30) });
console.log(Array.from({ length: 120 }, (_, i) => i));
console.log(Array.from({ length: 30 }, (_, i) => `item-${i}`));
console.log({ long: "w".repeat(200) });
console.log(["w".repeat(100), "v".repeat(100)]);
console.log({
  a: 1,
  b: 2,
  c: 3,
  d: 4,
  e: 5,
  f: 6,
  g: 7,
  h: 8,
  i: 9,
  j: 10,
  k: 11,
  l: 12,
  m: 13,
  n: 14,
  o: 15,
  p: 16,
  q: 17,
  r: 18,
  s: 19,
  t: 20,
  u: 21,
  v: 22,
  w: 23,
  x: 24,
  y: 25,
  z: 26,
  aa: 27,
});
console.log({
  f() {},
  get g() {
    return 1;
  },
  set s(v) {},
  get gs() {
    return 1;
  },
  set gs(v) {},
  arrow: () => 1,
});
console.log(
  Object.assign(() => {}, { prop: 1 }),
  Object.assign([1, 2], { extra: "x" }),
);
console.log(
  [
    ["a", 1],
    ["b", 2],
  ],
  [{ a: 1, b: { c: [1, 2, { d: 1 }] } }],
);
