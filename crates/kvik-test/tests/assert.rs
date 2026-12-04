//! `kvik:assert` copies `@std/assert` 1.0.19: the same names, the same returned values, and the same failure texts. The
//! only difference is the body of a failure of `assertEquals` and `assertStrictEquals`: the first line is the text of
//! std, and the second line names the first difference with its path, in place of a diff.
//!
//! The JavaScript of each test holds its cases with their expected outcomes, and `check` reports each case that differs.
//! An outcome is `ok` and the returned value, or the message of the error. The name of an `AssertionError` is left out,
//! and ` | ` stands for a line break. Each expected text follows `@std/assert` 1.0.19 on Deno, except the lines that
//! start with `at`, and the values in a failure: kvik shows them as JSON, and std shows them as `Deno.inspect`.

/// Run `source` as a module of a runtime with `kvik:assert`. It returns the cases that `check` reported.
#[expect(clippy::unwrap_used, reason = "a helper of a test fails by panicking")]
async fn run(name: &str, source: &str) -> Vec<String> {
    let runtime = kvik_core::testing::runtime(name).await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_test::install(&runtime).await.unwrap();
    let source = format!(
        r#"
        import * as assert from "kvik:assert";
        const lines = [];
        const text = (error) =>
          `${{error.name === "AssertionError" ? "" : `${{error.name}}: `}}${{error.message.split("\n").join(" | ")}}`;
        const check = async (name, run, expected) => {{
          const outcome = await Promise.resolve().then(run).then(
            (value) => value === undefined ? "ok" : `ok ${{value instanceof Error ? text(value) : value}}`,
            text,
          );
          if (outcome !== expected) lines.push(`${{name}}: got ${{outcome}}, expected ${{expected}}`);
        }};
        {source}
        globalThis.result = lines.join("\n");
        "#
    );
    let result = kvik_core::testing::run_module(&runtime, name, &source).await;
    result.lines().map(str::to_owned).collect()
}

#[tokio::test(flavor = "local")]
async fn a_failed_assert_has_the_text_of_std() {
    let lines = run(
        "kvik-assert-texts",
        r#"
        const cases = [
          ["assert", () => assert.assert(0), ""],
          ["assert with message", () => assert.assert(0, "boom"), "boom"],
          ["assertFalse", () => assert.assertFalse(1, "x"), "x"],
          ["assertNotEquals", () => assert.assertNotEquals({ a: 1 }, { a: 1 }), `Expected actual: {"a":1} not to be: {"a":1}.`],
          ["assertNotEquals with message", () => assert.assertNotEquals("x", "x", "m"), `Expected actual: "x" not to be: "x": m`],
          ["assertNotEquals bigint", () => assert.assertNotEquals(1n, 1n), "Expected actual: 1n not to be: 1n."],
          ["assertExists", () => assert.assertExists(null), `Expected actual: "null" to not be null or undefined.`],
          ["assertExists with message", () => assert.assertExists(undefined, "m"), `Expected actual: "undefined" to not be null or undefined: m`],
          ["assertInstanceOf", () => assert.assertInstanceOf(new Date(), Number), `Expected object to be an instance of "Number" but was "Date".`],
          ["assertInstanceOf same name", () => assert.assertInstanceOf(new (class A {})(), class A {}), `Expected object to be an instance of "A".`],
          ["assertInstanceOf function", () => assert.assertInstanceOf(() => 1, Number), `Expected object to be an instance of "Number" but was not an instanced object.`],
          ["assertInstanceOf null", () => assert.assertInstanceOf(null, Number, "m"), `Expected object to be an instance of "Number" but was "null": m`],
          ["assertInstanceOf number", () => assert.assertInstanceOf(1, Date), `Expected object to be an instance of "Date" but was "number".`],
          ["assertMatch", () => assert.assertMatch("abc", /x/), `Expected actual: "abc" to match: "/x/".`],
          ["assertStringIncludes", () => assert.assertStringIncludes("abc", "x", "m"), `Expected actual: "abc" to contain: "x": m`],
          ["assertArrayIncludes", () => assert.assertArrayIncludes([1, 2], [3]), `Expected actual: "[1,2]" to include: "[3]". | missing: [3]`],
          ["assertArrayIncludes object", () => assert.assertArrayIncludes([{ a: 1 }], [{ a: 2 }], "m"), `Expected actual: "[{"a":1}]" to include: "[{"a":2}]": m | missing: [{"a":2}]`],
          ["assertArrayIncludes found", () => assert.assertArrayIncludes([{ a: 1 }, 2, NaN], [{ a: 1 }, NaN]), "ok"],
          ["assertIsError", () => assert.assertIsError(null), `Expected "error" to be an Error object.`],
          ["assertIsError message", () => assert.assertIsError(new Error("abc"), Error, /x/, "m"), `Expected error message to include /x/, but got "abc": m`],
          ["assertIsError string", () => assert.assertIsError(new Error("abc"), Error, "x"), `Expected error message to include "x", but got "abc".`],
          ["assertIsError class", () => assert.assertIsError(new Error("abc"), TypeError), `Expected error to be instance of "TypeError", but was "Error".`],
          ["assertIsError ansi", () => assert.assertIsError(new Error("\u001b[31mabc\u001b[39m"), Error, "abc"), "ok"],
          ["fail", () => assert.fail(), "Failed assertion."],
          ["fail with message", () => assert.fail("m"), "Failed assertion: m"],
          ["unreachable", () => assert.unreachable(), "Unreachable."],
          ["unreachable with message", () => assert.unreachable("m"), "Unreachable: m"],
        ];
        for (const [name, run, expected] of cases) await check(name, run, expected);
        "#,
    )
    .await;

    assert_eq!(lines, Vec::<String>::new());
}

#[tokio::test(flavor = "local")]
async fn assert_equals_names_the_first_difference_after_the_line_of_std() {
    let lines = run(
        "kvik-assert-equals",
        r#"
        class Point { constructor(x) { this.x = x; } }
        const loop = { n: 1 };
        loop.self = loop;
        const other = { n: 2 };
        other.self = other;
        const symbol = Symbol("s");
        // A weak reference does not keep its target alive, so the test holds the targets.
        const targets = [{ a: 1 }, { a: 2 }];
        const notEqual = (detail, suffix = ".") => `Values are not equal${suffix} | ${detail}`;
        const cases = [
          ["number", () => assert.assertEquals(1, 2), notEqual("at the value: expected 2, got 1")],
          ["message", () => assert.assertEquals(1, 2, "why"), notEqual("at the value: expected 2, got 1", ": why")],
          ["deep", () => assert.assertEquals({ a: { b: [1, 2] } }, { a: { b: [1, 3] } }), notEqual("at .a.b[1]: expected 3, got 2")],
          ["missing key", () => assert.assertEquals({ a: 1 }, { a: 1, "b-c": 2 }), notEqual(`at ["b-c"]: expected 2, got no key`)],
          ["extra key", () => assert.assertEquals({ a: 1, b: 2 }, { a: 1 }), notEqual("at .b: expected no key, got 2")],
          ["undefined key", () => assert.assertEquals({ a: undefined }, {}), notEqual("at .a: expected no key, got undefined")],
          ["array length", () => assert.assertEquals([1, 2], [1, 2, 3]), notEqual("at the value: expected 3 items, got 2")],
          ["prototype", () => assert.assertEquals(new Point(1), { x: 1 }), notEqual(`at the value: expected {"x":1}, got {"x":1} (another prototype)`)],
          ["class field", () => assert.assertEquals(new Point(1), new Point(2)), notEqual("at .x: expected 2, got 1")],
          ["symbol key", () => assert.assertEquals({ [symbol]: 1 }, { [symbol]: 2 }), notEqual("at [Symbol(s)]: expected 2, got 1")],
          ["date", () => assert.assertEquals(new Date(1), new Date(2)), notEqual(`at the value: expected "1970-01-01T00:00:00.002Z", got "1970-01-01T00:00:00.001Z"`)],
          ["typed array", () => assert.assertEquals(new Uint8Array([1, 2]), new Uint8Array([1, 3])), notEqual("at [1]: expected 3, got 2")],
          ["typed array length", () => assert.assertEquals(new Uint8Array([1]), new Uint8Array([1, 2])), notEqual("at the value: expected 2 items, got 1")],
          ["buffer", () => assert.assertEquals(new Uint8Array([1]).buffer, new Uint8Array([2]).buffer), notEqual("at [0]: expected 2, got 1")],
          ["map", () => assert.assertEquals(new Map([["k", { a: 1 }]]), new Map([["k", { a: 2 }]])), notEqual(`at .get("k").a: expected 2, got 1`)],
          ["map entry", () => assert.assertEquals(new Map([["k", 1]]), new Map([["j", 1]])), notEqual(`at .get("j"): expected 1, got no entry`)],
          ["map size", () => assert.assertEquals(new Map([["k", 1]]), new Map()), notEqual("at the value: expected 0 entries, got 1")],
          ["map object key", () => assert.assertEquals(new Map([[{ k: 1 }, 1]]), new Map([[{ k: 2 }, 1]])), notEqual(`at .get({"k":2}): expected 1, got no entry`)],
          ["set", () => assert.assertEquals(new Set([1]), new Set([2])), notEqual("at the value: expected the value 2, got none")],
          ["set size", () => assert.assertEquals(new Set([1]), new Set([1, 2])), notEqual("at the value: expected 2 values, got 1")],
          ["weak reference", () => assert.assertEquals(new WeakRef(targets[0]), new WeakRef(targets[1])), notEqual("at .deref().a: expected 2, got 1")],
          ["regular expression", () => assert.assertEquals(/a/g, /b/g), notEqual(`at the value: expected "/b/g", got "/a/g"`)],
          ["cycle", () => assert.assertEquals(loop, other), notEqual("at .n: expected 2, got 1")],
          ["equal", () => assert.assertEquals({ a: [1, new Map([[1, new Set([2])]])] }, { a: [1, new Map([[1, new Set([2])]])] }), "ok"],
          ["long", () => assert.assertEquals("x".repeat(300), "y"), notEqual(`at the value: expected "y", got "${"x".repeat(199)}…`)],
        ];
        for (const [name, run, expected] of cases) await check(name, run, expected);
        "#,
    )
    .await;

    assert_eq!(lines, Vec::<String>::new());
}

#[tokio::test(flavor = "local")]
async fn assert_strict_equals_tells_a_copy_from_another_value() {
    let lines = run(
        "kvik-assert-strict",
        r#"
        const value = { a: 1 };
        const cases = [
          ["number", () => assert.assertStrictEquals(1, 2), "Values are not strictly equal. | at the value: expected 2, got 1"],
          ["message", () => assert.assertStrictEquals("a", "b", "m"), `Values are not strictly equal: m | at the value: expected "b", got "a"`],
          ["NaN", () => assert.assertStrictEquals(NaN, NaN), "ok"],
          ["same reference", () => assert.assertStrictEquals(value, value), "ok"],
          ["copy", () => assert.assertStrictEquals({ a: 1 }, { a: 1 }), `Values have the same structure but are not reference-equal. |  |     {"a":1} | `],
          ["copy with message", () => assert.assertStrictEquals([1, 2], [1, 2], "m"), "Values have the same structure but are not reference-equal: m |  |     [1,2] | "],
          ["zero", () => assert.assertStrictEquals(0, -0), "Values are not strictly equal. | at the value: expected -0, got 0"],
        ];
        for (const [name, run, expected] of cases) await check(name, run, expected);
        "#,
    )
    .await;

    assert_eq!(lines, Vec::<String>::new());
}

#[tokio::test(flavor = "local")]
async fn assert_throws_and_assert_rejects_return_the_error_and_check_its_class() {
    let lines = run(
        "kvik-assert-throws",
        r#"
        const throwing = (error) => () => { throw error; };
        const rejecting = (error) => async () => { throw error; };
        const cases = [
          ["throws none", () => assert.assertThrows(() => 1), "Expected function to throw."],
          ["throws none with message", () => assert.assertThrows(() => 1, "m"), "Expected function to throw: m"],
          ["throws returns the error", () => assert.assertThrows(throwing(new TypeError("hi"))), "ok TypeError: hi"],
          ["throws returns a non-error", () => assert.assertThrows(throwing("s")), "ok s"],
          ["throws wrong class", () => assert.assertThrows(throwing(new TypeError("hi")), RangeError), `Expected error to be instance of "RangeError", but was "TypeError".`],
          ["throws right class", () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "h"), "ok TypeError: hi"],
          ["throws wrong text", () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "zz"), `Expected error message to include "zz", but got "hi".`],
          ["throws wrong text with message", () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "zz", "m"), `Expected error message to include "zz", but got "hi": m`],
          ["throws non-error with class", () => assert.assertThrows(throwing("s"), Error), "A non-Error object was thrown."],
          ["rejects none", () => assert.assertRejects(async () => 1), "Expected function to reject."],
          ["rejects sync throw", () => assert.assertRejects(throwing(new Error("x"))), "Function throws when expected to reject."],
          ["rejects no promise", () => assert.assertRejects(() => 1, "m"), "Function throws when expected to reject: m"],
          ["rejects returns the error", () => assert.assertRejects(rejecting(new TypeError("t"))), "ok TypeError: t"],
          ["rejects wrong class", () => assert.assertRejects(rejecting(new TypeError("t")), RangeError), `Expected error to be instance of "RangeError", but was "TypeError".`],
          ["rejects non-error with class", () => assert.assertRejects(rejecting("s"), Error), "A non-Error object was rejected."],
          ["rejects right class", () => assert.assertRejects(rejecting(new TypeError("t")), TypeError, "t", "m"), "ok TypeError: t"],
          ["rejects thenable", () => assert.assertRejects(() => ({ then: (_, reject) => reject(new Error("th")) })), "ok Error: th"],
          ["the error itself", async () => {
            const error = new RangeError("same");
            return `${assert.assertThrows(throwing(error)) === error} ${await assert.assertRejects(rejecting(error)) === error}`;
          }, "ok true true"],
          ["a class is no assertion error", () => assert.assertThrows(throwing(new RangeError("r")), RangeError) instanceof assert.AssertionError, "ok false"],
          ["assertion error", () => assert.assertThrows(() => assert.fail("m"), assert.AssertionError, "m").name, "ok AssertionError"],
          ["assertion error cause", () => new assert.AssertionError("x", { cause: "c" }).cause, "ok c"],
        ];
        for (const [name, run, expected] of cases) await check(name, run, expected);
        "#,
    )
    .await;

    assert_eq!(lines, Vec::<String>::new());
}

/// The expected results are the results of `equal` in `@std/assert` 1.0.19 on Deno.
#[tokio::test(flavor = "local")]
async fn equal_follows_the_rules_of_std() {
    let lines = run(
        "kvik-assert-equal-rules",
        r#"
        const loop = { n: 1 };
        loop.self = loop;
        const same = { n: 1 };
        same.self = same;
        const targets = [{ a: 1 }, { a: 1 }];
        class Base { constructor(x) { this.x = x; } }
        class Derived extends Base { get y() { return 1; } }
        const cases = [
          ["NaN", NaN, NaN, true],
          ["zero", 0, -0, true],
          ["primitive types", 1, "1", false],
          ["object", { a: 1 }, { a: 1 }, true],
          ["object diff", { a: 1 }, { a: 2 }, false],
          ["null prototype", Object.create(null), {}, true],
          ["class", new Base(1), { x: 1 }, false],
          ["derived class", new Derived(1), new Derived(1), true],
          ["derived class and base", new Derived(1), new Base(1), false],
          ["date", new Date(1), new Date(1), true],
          ["date diff", new Date(1), new Date(2), false],
          ["date NaN", new Date(NaN), new Date(NaN), true],
          ["typed array", new Uint8Array([1, 2]), new Uint8Array([1, 2]), true],
          ["typed array diff", new Uint8Array([1, 2]), new Uint8Array([1, 3]), false],
          ["typed array type", new Uint8Array([1]), new Int8Array([1]), false],
          ["typed array NaN", new Float64Array([NaN]), new Float64Array([NaN]), true],
          ["buffer", new Uint8Array([1]).buffer, new Uint8Array([1]).buffer, true],
          ["buffer diff", new Uint8Array([1]).buffer, new Uint8Array([2]).buffer, false],
          ["shared buffer", new SharedArrayBuffer(2), new SharedArrayBuffer(2), true],
          ["data view", new DataView(new ArrayBuffer(1)), new DataView(new ArrayBuffer(1)), true],
          ["map", new Map([[1, { a: 1 }]]), new Map([[1, { a: 1 }]]), true],
          ["map diff", new Map([[1, 1]]), new Map([[1, 2]]), false],
          ["map object key", new Map([[{ k: 1 }, 1]]), new Map([[{ k: 1 }, 1]]), true],
          ["map object key diff", new Map([[{ k: 1 }, 1]]), new Map([[{ k: 2 }, 1]]), false],
          ["set", new Set([1, 2]), new Set([2, 1]), true],
          ["set diff", new Set([1]), new Set([2]), false],
          ["set object", new Set([{ a: 1 }]), new Set([{ a: 1 }]), true],
          ["set and map", new Set([1]), new Map([[1, 1]]), false],
          ["weak ref", new WeakRef(targets[0]), new WeakRef(targets[1]), true],
          ["cycle", loop, same, true],
          ["symbol key", { [Symbol.for("s")]: 1 }, { [Symbol.for("s")]: 1 }, true],
          ["symbol key diff", { [Symbol.for("s")]: 1 }, { [Symbol.for("s")]: 2 }, false],
          ["undefined key", { a: undefined }, {}, false],
          ["array", [1, [2]], [1, [2]], true],
          ["array diff", [1, 2], [1, 2, 3], false],
          ["array and object", [], {}, false],
          ["regular expression", /a/g, /a/g, true],
          ["regular expression diff", /a/g, /b/g, false],
          ["URL", new URL("http://a/b"), new URL("http://a/b"), true],
          ["URL diff", new URL("http://a/b"), new URL("http://a/c"), false],
          ["search parameters", new URLSearchParams("a=1"), new URLSearchParams("a=1"), true],
          ["error", new Error("a"), new Error("a"), false],
          ["function", () => 1, () => 1, false],
        ];
        for (const [name, left, right, expected] of cases) {
          if (assert.equal(left, right) !== expected) lines.push(`${name} => expected ${expected}`);
        }
        for (const [name, Weak] of [["weak map", WeakMap], ["weak set", WeakSet]]) {
          lines.push(`${name} => ${await Promise.resolve().then(() => assert.equal(new Weak(), new Weak())).catch(text)}`);
        }
        "#,
    )
    .await;

    assert_eq!(
        lines,
        [
            "weak map => TypeError: Cannot compare WeakMap instances",
            "weak set => TypeError: Cannot compare WeakSet instances",
        ]
    );
}
