// structuredClone of the supported types and its errors.
const source = {
  n: 1,
  s: "s",
  d: new Date(0),
  r: /x/g,
  m: new Map([[1, { a: 1 }]]),
  set: new Set([1]),
  arr: [1, [2]],
  u: new Uint8Array([1, 2]),
  big: 1n,
  nested: { deep: { v: 1 } },
};
source.self = source;
const copy = structuredClone(source);
console.log(copy !== source, copy.self === copy, copy.d instanceof Date, copy.m.get(1), copy.u, copy.nested.deep.v);
console.log(
  structuredClone(new Error("boom")).message,
  structuredClone(undefined),
  structuredClone(null),
  structuredClone(-0),
);
for (const run of [
  () => structuredClone(() => {}),
  () => structuredClone(Symbol("x")),
  () => structuredClone({ f() {} }),
]) {
  try {
    run();
  } catch (error) {
    console.log(error.name, error.code, error.message);
  }
}
