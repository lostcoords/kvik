// A rejection whose reason has no stack reaches uncaughtException as an UnhandledPromiseRejection, whose message writes
// the reason as V8 does without calling it; an error stays.
process.on("uncaughtException", (error, origin) => {
  console.log(error.constructor.name, error.name, error.code, origin);
  console.log(JSON.stringify(error.message.slice(error.message.indexOf("reason"))));
});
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
  new Date(0),
  new TypeError("typed"),
];
reasons.forEach((reason, index) => setTimeout(() => Promise.reject(reason), index * 3));
