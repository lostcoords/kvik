// Errors printed by console.log, reduced to what does not hold a stack.
const error = new TypeError("bad", { cause: "root" });
console.log(error.name, error.message, error.cause, String(error), error instanceof Error);
console.log(Object.prototype.toString.call(error), JSON.stringify(Object.keys(error)), JSON.stringify(error));
const custom = new Error("with props");
custom.code = "E_CUSTOM";
console.log(JSON.stringify(Object.keys(custom)), custom.code);
class MyError extends Error {
  constructor(message) {
    super(message);
    this.name = "MyError";
  }
}
const mine = new MyError("mine");
console.log(mine.name, mine.message, String(mine), mine instanceof MyError, mine instanceof Error);
console.log(typeof error.stack, error.stack.split("\n")[0]);
const aggregate = new AggregateError([new Error("a"), new Error("b")], "many");
console.log(aggregate.name, aggregate.message, aggregate.errors.length);
console.log(JSON.stringify({ message: error.message }), JSON.stringify([error.name]));
console.log(
  Error("no new") instanceof Error,
  Error.prototype.name,
  TypeError.prototype.name,
  new RangeError("r").toString(),
);
