// How console.log prints the basic values.
console.log(1, -0, 0.1 + 0.2, 1e21, 1e-7, NaN, Infinity, 123456789012345678901234567890n);
console.log("str", ["str"], { s: "it's", d: 'say "hi"', b: `both ' and "`, n: "line\nbreak" });
console.log(true, null, undefined, Symbol("sym"), Symbol(), Symbol.iterator);
console.log([], {}, [[]], [{}], { a: {} }, [undefined, null], [, 1], [1, , 2, , ,]);
console.log(
  function foo() {},
  () => {},
  async () => {},
  function* gen() {},
  async function* agen() {},
  class A {},
  class B extends Array {},
);
console.log(new Date(0), new Date(NaN), /re/gi, new Error("msg").message);
console.log(
  Object.create(null),
  Object.create({ inherited: 1 }),
  new (class Point {
    constructor() {
      this.x = 1;
    }
  })(),
);
console.log(
  [1, 2, 3].map(String),
  new Array(5),
  new Array(3).fill(0),
  Array.from({ length: 3 }, (_, i) => i * 2),
);
console.log({ "key with space": 1, valid_id: 2, 3: 4, [Symbol("k")]: 5, "a-b": 6 });
console.log(new Number(1), new String("s"), new Boolean(false), Object(1n), Object(Symbol("w")));
