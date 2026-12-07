// A rejection whose reason has no stack reaches uncaughtException as an UnhandledPromiseRejection, whose message writes
// the reason as V8 does without calling it; an error stays.
class Foo {}
const reasons = [
  42,
  "text",
  null,
  undefined,
  {},
  [1, 2],
  Symbol("s"),
  Object.create(null),
  new Foo(),
  () => {},
  10n,
  Object.create(Error.prototype),
  { toString: () => "own" },
  new Map(),
  new Set(),
  new Date(0),
  /abc/,
  new Boolean(true),
  new Number(42),
  new String("abc"),
  new TypeError("typed"),
  {
    toString: () => "x",
    get [Symbol.toStringTag]() {
      throw new Error("tag boom");
    },
  },
  { toString: () => "x", [Symbol.toStringTag]: "CustomTag" },
  Object.assign(new Uint8Array(1), { toString: () => "x" }),
  Object.assign(Object.create(Date.prototype), { toString: () => "x" }),
  Object.setPrototypeOf(new Date(0), null),
  Object.assign(Object.create(Error.prototype), { name: 123, message: "m" }),
  Object.assign(Object.create(Error.prototype), { toString: () => "x", name: "E", message: "m" }),
  Object.assign(Object.create(Error.prototype), { toString: Object.prototype.toString, name: "E", message: "m" }),
  Object.defineProperty(Object.create(Error.prototype), "name", {
    get() {
      throw new Error("name boom");
    },
  }),
];

let index = 0;
process.on("uncaughtException", (error, origin) => {
  console.log(error.constructor.name, error.name, error.code, origin);
  console.log(JSON.stringify(error.message.slice(error.message.indexOf("reason"))));
  index += 1;
  if (index < reasons.length) Promise.reject(reasons[index]);
});
Promise.reject(reasons[0]);
