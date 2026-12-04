/**
 * The cases of the parity test of `kvik:assert`. `generate.ts` runs them with `@std/assert` 1.0.19 on Deno and writes
 * each outcome to `expected.json`, and `tests/assert.rs` runs them with `kvik:assert` and compares.
 */

/**
 * The outcome of each case with the assertions of `assert`: `ok` and the returned value, or the name and the message of
 * the error. The name of an `AssertionError` is left out.
 *
 * @param assert The module of the assertions.
 * @returns The name and the outcome of each case.
 */
export async function outcomes(assert: typeof import("jsr:@std/assert@1.0.19")): Promise<{ name: string; outcome: string }[]> {
  class Point { constructor(x) { this.x = x; } }
  const loop = { n: 1 };
  loop.self = loop;
  const other = { n: 2 };
  other.self = other;
  const symbol = Symbol("s");
  const targets = [{ a: 1 }, { a: 2 }];
  const value = { a: 1 };
  const throwing = (error) => () => { throw error; };
  const rejecting = (error) => async () => { throw error; };
  const same = { n: 1 };
  same.self = same;
  const equalTargets = [{ a: 1 }, { a: 1 }];
  class Base { constructor(x) { this.x = x; } }
  class Derived extends Base { get y() { return 1; } }
  const text = (error: Error): string => `${error.name === "AssertionError" ? "" : `${error.name}: `}${error.message}`;
  const cases: [string, () => unknown][] = [
    ["assert", () => assert.assert(0)],
    ["assert with message", () => assert.assert(0, "boom")],
    ["assertFalse", () => assert.assertFalse(1, "x")],
    ["assertNotEquals", () => assert.assertNotEquals({ a: 1 }, { a: 1 })],
    ["assertNotEquals with message", () => assert.assertNotEquals("x", "x", "m")],
    ["assertNotEquals bigint", () => assert.assertNotEquals(1n, 1n)],
    ["assertExists", () => assert.assertExists(null)],
    ["assertExists with message", () => assert.assertExists(undefined, "m")],
    ["assertInstanceOf", () => assert.assertInstanceOf(new Date(), Number)],
    ["assertInstanceOf same name", () => assert.assertInstanceOf(new (class A {})(), class A {})],
    ["assertInstanceOf function", () => assert.assertInstanceOf(() => 1, Number)],
    ["assertInstanceOf null", () => assert.assertInstanceOf(null, Number, "m")],
    ["assertInstanceOf number", () => assert.assertInstanceOf(1, Date)],
    ["assertMatch", () => assert.assertMatch("abc", /x/)],
    ["assertStringIncludes", () => assert.assertStringIncludes("abc", "x", "m")],
    ["assertArrayIncludes", () => assert.assertArrayIncludes([1, 2], [3])],
    ["assertArrayIncludes object", () => assert.assertArrayIncludes([{ a: 1 }], [{ a: 2 }], "m")],
    ["assertArrayIncludes found", () => assert.assertArrayIncludes([{ a: 1 }, 2, NaN], [{ a: 1 }, NaN])],
    ["assertIsError", () => assert.assertIsError(null)],
    ["assertIsError message", () => assert.assertIsError(new Error("abc"), Error, /x/, "m")],
    ["assertIsError string", () => assert.assertIsError(new Error("abc"), Error, "x")],
    ["assertIsError class", () => assert.assertIsError(new Error("abc"), TypeError)],
    ["assertIsError ansi", () => assert.assertIsError(new Error("\u001b[31mabc\u001b[39m"), Error, "abc")],
    ["fail", () => assert.fail()],
    ["fail with message", () => assert.fail("m")],
    ["unreachable", () => assert.unreachable()],
    ["unreachable with message", () => assert.unreachable("m")],
    ["number", () => assert.assertEquals(1, 2)],
    ["message", () => assert.assertEquals(1, 2, "why")],
    ["deep", () => assert.assertEquals({ a: { b: [1, 2] } }, { a: { b: [1, 3] } })],
    ["missing key", () => assert.assertEquals({ a: 1 }, { a: 1, "b-c": 2 })],
    ["extra key", () => assert.assertEquals({ a: 1, b: 2 }, { a: 1 })],
    ["undefined key", () => assert.assertEquals({ a: undefined }, {})],
    ["array length", () => assert.assertEquals([1, 2], [1, 2, 3])],
    ["prototype", () => assert.assertEquals(new Point(1), { x: 1 })],
    ["class field", () => assert.assertEquals(new Point(1), new Point(2))],
    ["symbol key", () => assert.assertEquals({ [symbol]: 1 }, { [symbol]: 2 })],
    ["date", () => assert.assertEquals(new Date(1), new Date(2))],
    ["typed array", () => assert.assertEquals(new Uint8Array([1, 2]), new Uint8Array([1, 3]))],
    ["typed array length", () => assert.assertEquals(new Uint8Array([1]), new Uint8Array([1, 2]))],
    ["buffer", () => assert.assertEquals(new Uint8Array([1]).buffer, new Uint8Array([2]).buffer)],
    ["map", () => assert.assertEquals(new Map([["k", { a: 1 }]]), new Map([["k", { a: 2 }]]))],
    ["map entry", () => assert.assertEquals(new Map([["k", 1]]), new Map([["j", 1]]))],
    ["map size", () => assert.assertEquals(new Map([["k", 1]]), new Map())],
    ["map object key", () => assert.assertEquals(new Map([[{ k: 1 }, 1]]), new Map([[{ k: 2 }, 1]]))],
    ["set", () => assert.assertEquals(new Set([1]), new Set([2]))],
    ["set size", () => assert.assertEquals(new Set([1]), new Set([1, 2]))],
    ["weak reference", () => assert.assertEquals(new WeakRef(targets[0]), new WeakRef(targets[1]))],
    ["regular expression", () => assert.assertEquals(/a/g, /b/g)],
    ["cycle", () => assert.assertEquals(loop, other)],
    ["equal", () => assert.assertEquals({ a: [1, new Map([[1, new Set([2])]])] }, { a: [1, new Map([[1, new Set([2])]])] })],
    ["long", () => assert.assertEquals("x".repeat(300), "y")],
    ["number", () => assert.assertStrictEquals(1, 2)],
    ["message", () => assert.assertStrictEquals("a", "b", "m")],
    ["NaN", () => assert.assertStrictEquals(NaN, NaN)],
    ["same reference", () => assert.assertStrictEquals(value, value)],
    ["copy", () => assert.assertStrictEquals({ a: 1 }, { a: 1 })],
    ["copy with message", () => assert.assertStrictEquals([1, 2], [1, 2], "m")],
    ["zero", () => assert.assertStrictEquals(0, -0)],
    ["throws none", () => assert.assertThrows(() => 1)],
    ["throws none with message", () => assert.assertThrows(() => 1, "m")],
    ["throws returns the error", () => assert.assertThrows(throwing(new TypeError("hi")))],
    ["throws returns a non-error", () => assert.assertThrows(throwing("s"))],
    ["throws wrong class", () => assert.assertThrows(throwing(new TypeError("hi")), RangeError)],
    ["throws right class", () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "h")],
    ["throws wrong text", () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "zz")],
    ["throws wrong text with message", () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "zz", "m")],
    ["throws non-error with class", () => assert.assertThrows(throwing("s"), Error)],
    ["rejects none", () => assert.assertRejects(async () => 1)],
    ["rejects sync throw", () => assert.assertRejects(throwing(new Error("x")))],
    ["rejects no promise", () => assert.assertRejects(() => 1, "m")],
    ["rejects returns the error", () => assert.assertRejects(rejecting(new TypeError("t")))],
    ["rejects wrong class", () => assert.assertRejects(rejecting(new TypeError("t")), RangeError)],
    ["rejects non-error with class", () => assert.assertRejects(rejecting("s"), Error)],
    ["rejects right class", () => assert.assertRejects(rejecting(new TypeError("t")), TypeError, "t", "m")],
    ["rejects thenable", () => assert.assertRejects(() => ({ then: (_, reject) => reject(new Error("th")) }))],
    ["the error itself", async () => {
            const error = new RangeError("same");
            return `$$${assert.assertThrows(throwing(error)) === error} $$${await assert.assertRejects(rejecting(error)) === error}`;
          }],
    ["a class is no assertion error", () => assert.assertThrows(throwing(new RangeError("r")), RangeError) instanceof assert.AssertionError],
    ["assertion error", () => assert.assertThrows(() => assert.fail("m"), assert.AssertionError, "m").name],
    ["assertion error cause", () => new assert.AssertionError("x", { cause: "c" }).cause],
    ["equal: " + "NaN", () => assert.equal(NaN, NaN)],
    ["equal: " + "zero", () => assert.equal(0, -0)],
    ["equal: " + "primitive types", () => assert.equal(1, "1")],
    ["equal: " + "object", () => assert.equal({ a: 1 }, { a: 1 })],
    ["equal: " + "object diff", () => assert.equal({ a: 1 }, { a: 2 })],
    ["equal: " + "null prototype", () => assert.equal(Object.create(null), {})],
    ["equal: " + "class", () => assert.equal(new Base(1), { x: 1 })],
    ["equal: " + "derived class", () => assert.equal(new Derived(1), new Derived(1))],
    ["equal: " + "derived class and base", () => assert.equal(new Derived(1), new Base(1))],
    ["equal: " + "date", () => assert.equal(new Date(1), new Date(1))],
    ["equal: " + "date diff", () => assert.equal(new Date(1), new Date(2))],
    ["equal: " + "date NaN", () => assert.equal(new Date(NaN), new Date(NaN))],
    ["equal: " + "typed array", () => assert.equal(new Uint8Array([1, 2]), new Uint8Array([1, 2]))],
    ["equal: " + "typed array diff", () => assert.equal(new Uint8Array([1, 2]), new Uint8Array([1, 3]))],
    ["equal: " + "typed array type", () => assert.equal(new Uint8Array([1]), new Int8Array([1]))],
    ["equal: " + "typed array NaN", () => assert.equal(new Float64Array([NaN]), new Float64Array([NaN]))],
    ["equal: " + "buffer", () => assert.equal(new Uint8Array([1]).buffer, new Uint8Array([1]).buffer)],
    ["equal: " + "buffer diff", () => assert.equal(new Uint8Array([1]).buffer, new Uint8Array([2]).buffer)],
    ["equal: " + "shared buffer", () => assert.equal(new SharedArrayBuffer(2), new SharedArrayBuffer(2))],
    ["equal: " + "data view", () => assert.equal(new DataView(new ArrayBuffer(1)), new DataView(new ArrayBuffer(1)))],
    ["equal: " + "map", () => assert.equal(new Map([[1, { a: 1 }]]), new Map([[1, { a: 1 }]]))],
    ["equal: " + "map diff", () => assert.equal(new Map([[1, 1]]), new Map([[1, 2]]))],
    ["equal: " + "map object key", () => assert.equal(new Map([[{ k: 1 }, 1]]), new Map([[{ k: 1 }, 1]]))],
    ["equal: " + "map object key diff", () => assert.equal(new Map([[{ k: 1 }, 1]]), new Map([[{ k: 2 }, 1]]))],
    ["equal: " + "set", () => assert.equal(new Set([1, 2]), new Set([2, 1]))],
    ["equal: " + "set diff", () => assert.equal(new Set([1]), new Set([2]))],
    ["equal: " + "set object", () => assert.equal(new Set([{ a: 1 }]), new Set([{ a: 1 }]))],
    ["equal: " + "set and map", () => assert.equal(new Set([1]), new Map([[1, 1]]))],
    ["equal: " + "weak ref", () => assert.equal(new WeakRef(equalTargets[0]), new WeakRef(equalTargets[1]))],
    ["equal: " + "cycle", () => assert.equal(loop, same)],
    ["equal: " + "symbol key", () => assert.equal({ [Symbol.for("s")]: 1 }, { [Symbol.for("s")]: 1 })],
    ["equal: " + "symbol key diff", () => assert.equal({ [Symbol.for("s")]: 1 }, { [Symbol.for("s")]: 2 })],
    ["equal: " + "undefined key", () => assert.equal({ a: undefined }, {})],
    ["equal: " + "array", () => assert.equal([1, [2]], [1, [2]])],
    ["equal: " + "array diff", () => assert.equal([1, 2], [1, 2, 3])],
    ["equal: " + "array and object", () => assert.equal([], {})],
    ["equal: " + "regular expression", () => assert.equal(/a/g, /a/g)],
    ["equal: " + "regular expression diff", () => assert.equal(/a/g, /b/g)],
    ["equal: " + "URL", () => assert.equal(new URL("http://a/b"), new URL("http://a/b"))],
    ["equal: " + "URL diff", () => assert.equal(new URL("http://a/b"), new URL("http://a/c"))],
    ["equal: " + "search parameters", () => assert.equal(new URLSearchParams("a=1"), new URLSearchParams("a=1"))],
    ["equal: " + "error", () => assert.equal(new Error("a"), new Error("a"))],
    ["equal: " + "function", () => assert.equal(() => 1, () => 1)],
    ["equal: weak map", () => assert.equal(new WeakMap(), new WeakMap())],
    ["equal: weak set", () => assert.equal(new WeakSet(), new WeakSet())],
  ];
  const results = [];
  for (const [name, run] of cases) {
    const outcome = await Promise.resolve()
      .then(run)
      .then(
        (value) => (value === undefined ? "ok" : `ok ${value instanceof Error ? text(value) : String(value)}`),
        text,
      );
    results.push({ name, outcome });
  }
  return results;
}
