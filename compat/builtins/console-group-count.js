// Groups, counters, and tables.
console.group("outer");
console.log("one\ntwo");
console.group();
console.warn("warn nested");
console.log({ a: 1, b: [1, 2] });
console.groupEnd();
console.groupEnd();
console.log("back");
console.count();
console.count();
console.count("x");
console.countReset();
console.count();
console.table([
  { a: 1, b: "x" },
  { a: 2, c: true },
]);
console.table([
  [1, 2],
  [3, 4],
]);
console.table({ r1: { c: 1 }, r2: { c: 2 } });
console.table([{ a: 1, b: 2 }], ["b"]);
console.table(5);
console.log(typeof console.time, typeof console.timeEnd, typeof console.timeLog);
