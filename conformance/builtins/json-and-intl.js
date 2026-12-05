// JSON and the language built-ins that output depends on.
const show = (...values) => console.log(values.map((value) => JSON.stringify(value)).join(" "));
console.log(JSON.stringify({ a: [1, { b: 2 }], c: undefined, d: () => 1, e: new Date(0), f: NaN }, null, 2));
console.log(JSON.stringify("é \ud800"), JSON.stringify({ k: 1n === 1n }), JSON.stringify([undefined]));
console.log(new Date(0).toISOString(), new Date(Date.UTC(2020, 0, 2)).toUTCString());
console.log((0.1).toFixed(20), (255).toString(16), (1e21).toString(), (123.456).toPrecision(4), (1e-7).toString());
show(
  [3, 1, 2].toSorted(),
  [1, 2, 3].at(-1),
  Object.groupBy([1, 2, 3], (n) => (n % 2 ? "odd" : "even")),
  "abc".at(-1),
  [1, [2, [3]]].flat(Infinity),
);
show("İ".toLowerCase().length, "ß".toUpperCase(), ["b", "a", "C"].sort());
console.log(Number.MAX_SAFE_INTEGER, 2 ** 53 + 2, 0.1 * 3, 5 / 3, -7 % 3, 2 ** -1074);
