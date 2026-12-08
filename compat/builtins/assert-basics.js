// node:assert: the passing calls and the error of the failing ones.
import assert from "node:assert";
import strict from "node:assert/strict";

assert(true);
assert.ok(1);
assert.equal(1, "1");
assert.strictEqual(1, 1);
assert.deepStrictEqual({ a: [1, 2] }, { a: [1, 2] });
assert.throws(() => {
  throw new TypeError("x");
}, TypeError);
await assert.rejects(Promise.reject(new Error("r")));
console.log(strict.equal === assert.strictEqual);
for (const run of [
  () => assert.strictEqual(1, 2),
  () => assert(false, "custom message"),
  () => assert.deepStrictEqual([1], [2]),
  () => assert.notStrictEqual(1, 1),
]) {
  try {
    run();
  } catch (error) {
    console.log(error.name, error.code, error.generatedMessage, error.message.split("\n")[0]);
  }
}
