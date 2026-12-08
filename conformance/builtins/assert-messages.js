// node:assert: the messages, the operators, and the properties of each failure, with the diffs of Node.
import assert from "node:assert";

const show = (run) => {
  try {
    run();
    console.log("no throw");
  } catch (error) {
    const { name, code, generatedMessage, operator, message } = error;
    console.log(JSON.stringify({ name, code, generatedMessage, operator, message, keys: Object.keys(error) }));
  }
};
show(() => assert.strictEqual(1, 2));
show(() => assert.strictEqual("a", "b"));
show(() => assert.strictEqual("hello world", "hello there"));
show(() => assert.strictEqual({ a: 1 }, { a: 1 }));
show(() => assert.equal(1, 2));
show(() => assert.notEqual(1, 1));
show(() => assert.notStrictEqual(1, 1));
show(() => assert(false));
show(() => assert.ok(0));
show(() => assert(false, "custom"));
show(() => assert(false, new TypeError("own")));
show(() => assert.deepStrictEqual([1], [2]));
show(() => assert.deepStrictEqual({ a: 1, b: [1, 2] }, { a: 1, b: [1, 3] }));
show(() => assert.deepEqual({ a: 1 }, { a: 2 }));
show(() => assert.notDeepStrictEqual({ a: 1 }, { a: 1 }));
show(() => assert.fail());
show(() => assert.fail("boom"));
show(() => assert.match("abc", /x/));
show(() => assert.doesNotMatch("abc", /b/));
show(() => assert.ifError(null));
show(() => assert.ifError(new Error("e1")));
show(() => assert.throws(() => {}));
show(() =>
  assert.throws(() => {
    throw new Error("m");
  }, /zzz/),
);
show(() =>
  assert.throws(
    () => {
      throw new Error("m");
    },
    { message: "n" },
  ),
);
show(() =>
  assert.throws(() => {
    throw new Error("m");
  }, RangeError),
);
show(() =>
  assert.doesNotThrow(() => {
    throw new Error("m");
  }),
);
show(() => assert.strictEqual(NaN, NaN));
show(() => assert.deepStrictEqual(new Set([1]), new Set([2])));
console.log(
  assert.strict === assert.strict.strict,
  typeof assert.AssertionError,
  assert.strict.equal === assert.strictEqual,
);
await assert.rejects(async () => {
  throw new Error("x");
}, Error);
await assert.rejects(Promise.resolve(1)).catch((e) => console.log(e.message));
await assert.doesNotReject(Promise.reject(new Error("q"))).catch((e) => console.log(e.message));
const e = new assert.AssertionError({ actual: 1, expected: 2, operator: "strictEqual" });
console.log(e.message, e.name, e.code);
