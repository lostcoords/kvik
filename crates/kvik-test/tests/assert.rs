//! `kvik:assert` copies `@std/assert` 1.0.19: the same names, the same returned values, and the same failure texts. The
//! only difference is the body of a failure of `assertEquals` and `assertStrictEquals`: the first line is the text of
//! std, and the second line names the first difference with its path, in place of a diff.

/// Run `source` as a module of a runtime with `kvik:assert`. The module sets `globalThis.result`.
#[expect(clippy::unwrap_used, reason = "a helper of a test fails by panicking")]
async fn run(name: &str, source: &str) -> Vec<String> {
    let runtime = kvik_core::testing::runtime(name).await;
    kvik_test::install(&runtime).await.unwrap();
    let source = format!(
        r#"
        import * as assert from "kvik:assert";
        const lines = [];
        const text = (error) => `${{error.name}}: ${{error.message.split("\n").join(" | ")}}`;
        const attempt = async (name, run) => {{
          const outcome = await Promise.resolve().then(run).then(
            (value) => `ok ${{value instanceof Error ? text(value) : String(value)}}`,
            (error) => text(error),
          );
          lines.push(`${{name}} => ${{outcome}}`);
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
        const cases = {
          assert: () => assert.assert(0),
          assertWithMessage: () => assert.assert(0, "boom"),
          assertFalse: () => assert.assertFalse(1, "x"),
          neq: () => assert.assertNotEquals({ a: 1 }, { a: 1 }),
          neqString: () => assert.assertNotEquals("x", "x", "m"),
          exists: () => assert.assertExists(null),
          existsWithMessage: () => assert.assertExists(undefined, "m"),
          instance: () => assert.assertInstanceOf(new Date(), Number),
          instanceSameName: () => assert.assertInstanceOf(new (class A {})(), class A {}),
          instanceFunction: () => assert.assertInstanceOf(() => 1, Number),
          instanceNull: () => assert.assertInstanceOf(null, Number, "m"),
          instanceNumber: () => assert.assertInstanceOf(1, Date),
          match: () => assert.assertMatch("abc", /x/),
          includes: () => assert.assertStringIncludes("abc", "x", "m"),
          array: () => assert.assertArrayIncludes([1, 2], [3]),
          arrayObject: () => assert.assertArrayIncludes([{ a: 1 }], [{ a: 2 }], "m"),
          isError: () => assert.assertIsError(null),
          isErrorMessage: () => assert.assertIsError(new Error("abc"), Error, /x/, "m"),
          isErrorString: () => assert.assertIsError(new Error("abc"), Error, "x"),
          isErrorClass: () => assert.assertIsError(new Error("abc"), TypeError),
          isErrorAnsi: () => assert.assertIsError(new Error("\u001b[31mabc\u001b[39m"), Error, "abc"),
          fail: () => assert.fail(),
          failWithMessage: () => assert.fail("m"),
          unreachable: () => assert.unreachable(),
          unreachableWithMessage: () => assert.unreachable("m"),
        };
        for (const [name, run] of Object.entries(cases)) await attempt(name, run);
        "#,
    )
    .await;

    assert_eq!(
        lines,
        [
            "assert => AssertionError: ",
            "assertWithMessage => AssertionError: boom",
            "assertFalse => AssertionError: x",
            r#"neq => AssertionError: Expected actual: {"a":1} not to be: {"a":1}."#,
            r#"neqString => AssertionError: Expected actual: "x" not to be: "x": m"#,
            r#"exists => AssertionError: Expected actual: "null" to not be null or undefined."#,
            r#"existsWithMessage => AssertionError: Expected actual: "undefined" to not be null or undefined: m"#,
            r#"instance => AssertionError: Expected object to be an instance of "Number" but was "Date"."#,
            r#"instanceSameName => AssertionError: Expected object to be an instance of "A"."#,
            r#"instanceFunction => AssertionError: Expected object to be an instance of "Number" but was not an instanced object."#,
            r#"instanceNull => AssertionError: Expected object to be an instance of "Number" but was "null": m"#,
            r#"instanceNumber => AssertionError: Expected object to be an instance of "Date" but was "number"."#,
            r#"match => AssertionError: Expected actual: "abc" to match: "/x/"."#,
            r#"includes => AssertionError: Expected actual: "abc" to contain: "x": m"#,
            r#"array => AssertionError: Expected actual: "[1,2]" to include: "[3]". | missing: [3]"#,
            r#"arrayObject => AssertionError: Expected actual: "[{"a":1}]" to include: "[{"a":2}]": m | missing: [{"a":2}]"#,
            r#"isError => AssertionError: Expected "error" to be an Error object."#,
            r#"isErrorMessage => AssertionError: Expected error message to include /x/, but got "abc": m"#,
            r#"isErrorString => AssertionError: Expected error message to include "x", but got "abc"."#,
            r#"isErrorClass => AssertionError: Expected error to be instance of "TypeError", but was "Error"."#,
            "isErrorAnsi => ok undefined",
            "fail => AssertionError: Failed assertion.",
            "failWithMessage => AssertionError: Failed assertion: m",
            "unreachable => AssertionError: Unreachable.",
            "unreachableWithMessage => AssertionError: Unreachable: m",
        ]
    );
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
        const cases = {
          number: () => assert.assertEquals(1, 2),
          withMessage: () => assert.assertEquals(1, 2, "why"),
          string: () => assert.assertEquals("a", "b"),
          deep: () => assert.assertEquals({ a: { b: [1, 2] } }, { a: { b: [1, 3] } }),
          missingKey: () => assert.assertEquals({ a: 1 }, { a: 1, "b-c": 2 }),
          extraKey: () => assert.assertEquals({ a: 1, b: 2 }, { a: 1 }),
          undefinedKey: () => assert.assertEquals({ a: undefined }, {}),
          arrayLength: () => assert.assertEquals([1, 2], [1, 2, 3]),
          prototype: () => assert.assertEquals(new Point(1), { x: 1 }),
          classField: () => assert.assertEquals(new Point(1), new Point(2)),
          symbolKey: () => assert.assertEquals({ [symbol]: 1 }, { [symbol]: 2 }),
          date: () => assert.assertEquals(new Date(1), new Date(2)),
          typed: () => assert.assertEquals(new Uint8Array([1, 2]), new Uint8Array([1, 3])),
          typedLength: () => assert.assertEquals(new Uint8Array([1]), new Uint8Array([1, 2])),
          buffer: () => assert.assertEquals(new Uint8Array([1]).buffer, new Uint8Array([2]).buffer),
          map: () => assert.assertEquals(new Map([["k", { a: 1 }]]), new Map([["k", { a: 2 }]])),
          mapEntry: () => assert.assertEquals(new Map([["k", 1]]), new Map([["j", 1]])),
          mapSize: () => assert.assertEquals(new Map([["k", 1]]), new Map()),
          mapObjectKey: () => assert.assertEquals(new Map([[{ k: 1 }, 1]]), new Map([[{ k: 2 }, 1]])),
          set: () => assert.assertEquals(new Set([1]), new Set([2])),
          setSize: () => assert.assertEquals(new Set([1]), new Set([1, 2])),
          weakRef: () => assert.assertEquals(new WeakRef(targets[0]), new WeakRef(targets[1])),
          regExp: () => assert.assertEquals(/a/g, /b/g),
          cycle: () => assert.assertEquals(loop, other),
          equal: () => assert.assertEquals({ a: [1, new Map([[1, new Set([2])]])] }, { a: [1, new Map([[1, new Set([2])]])] }),
          long: () => assert.assertEquals("x".repeat(300), "y"),
        };
        for (const [name, run] of Object.entries(cases)) await attempt(name, run);
        "#,
    )
    .await;

    let long = format!(
        "long => AssertionError: Values are not equal. | at the value: expected \"y\", got \"{}…",
        "x".repeat(199)
    );
    assert_eq!(
        lines,
        [
            "number => AssertionError: Values are not equal. | at the value: expected 2, got 1",
            "withMessage => AssertionError: Values are not equal: why | at the value: expected 2, got 1",
            r#"string => AssertionError: Values are not equal. | at the value: expected "b", got "a""#,
            "deep => AssertionError: Values are not equal. | at .a.b[1]: expected 3, got 2",
            r#"missingKey => AssertionError: Values are not equal. | at ["b-c"]: expected 2, got no key"#,
            "extraKey => AssertionError: Values are not equal. | at .b: expected no key, got 2",
            "undefinedKey => AssertionError: Values are not equal. | at .a: expected no key, got undefined",
            "arrayLength => AssertionError: Values are not equal. | at the value: expected 3 items, got 2",
            r#"prototype => AssertionError: Values are not equal. | at the value: expected {"x":1}, got {"x":1} (another prototype)"#,
            "classField => AssertionError: Values are not equal. | at .x: expected 2, got 1",
            "symbolKey => AssertionError: Values are not equal. | at [Symbol(s)]: expected 2, got 1",
            r#"date => AssertionError: Values are not equal. | at the value: expected "1970-01-01T00:00:00.002Z", got "1970-01-01T00:00:00.001Z""#,
            "typed => AssertionError: Values are not equal. | at [1]: expected 3, got 2",
            "typedLength => AssertionError: Values are not equal. | at the value: expected 2 items, got 1",
            "buffer => AssertionError: Values are not equal. | at [0]: expected 2, got 1",
            r#"map => AssertionError: Values are not equal. | at .get("k").a: expected 2, got 1"#,
            r#"mapEntry => AssertionError: Values are not equal. | at .get("j"): expected 1, got no entry"#,
            "mapSize => AssertionError: Values are not equal. | at the value: expected 0 entries, got 1",
            r#"mapObjectKey => AssertionError: Values are not equal. | at .get({"k":2}): expected 1, got no entry"#,
            "set => AssertionError: Values are not equal. | at the value: expected the value 2, got none",
            "setSize => AssertionError: Values are not equal. | at the value: expected 2 values, got 1",
            "weakRef => AssertionError: Values are not equal. | at .deref().a: expected 2, got 1",
            r#"regExp => AssertionError: Values are not equal. | at the value: expected "/b/g", got "/a/g""#,
            "cycle => AssertionError: Values are not equal. | at .n: expected 2, got 1",
            "equal => ok undefined",
            long.as_str(),
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn assert_strict_equals_tells_a_copy_from_another_value() {
    let lines = run(
        "kvik-assert-strict",
        r#"
        const value = { a: 1 };
        const cases = {
          number: () => assert.assertStrictEquals(1, 2),
          withMessage: () => assert.assertStrictEquals("a", "b", "m"),
          nan: () => assert.assertStrictEquals(NaN, NaN),
          sameReference: () => assert.assertStrictEquals(value, value),
          copy: () => assert.assertStrictEquals({ a: 1 }, { a: 1 }),
          copyWithMessage: () => assert.assertStrictEquals([1, 2], [1, 2], "m"),
          zero: () => assert.assertStrictEquals(0, -0),
        };
        for (const [name, run] of Object.entries(cases)) await attempt(name, run);
        "#,
    )
    .await;

    assert_eq!(
        lines,
        [
            "number => AssertionError: Values are not strictly equal. | at the value: expected 2, got 1",
            r#"withMessage => AssertionError: Values are not strictly equal: m | at the value: expected "b", got "a""#,
            "nan => ok undefined",
            "sameReference => ok undefined",
            r#"copy => AssertionError: Values have the same structure but are not reference-equal. |  |     {"a":1} | "#,
            r"copyWithMessage => AssertionError: Values have the same structure but are not reference-equal: m |  |     [1,2] | ",
            "zero => AssertionError: Values are not strictly equal. | at the value: expected -0, got 0",
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn assert_throws_and_assert_rejects_return_the_error_and_check_its_class() {
    let lines = run(
        "kvik-assert-throws",
        r#"
        const throwing = (error) => () => { throw error; };
        const rejecting = (error) => async () => { throw error; };
        const cases = {
          none: () => assert.assertThrows(() => 1),
          noneWithMessage: () => assert.assertThrows(() => 1, "m"),
          returned: () => assert.assertThrows(throwing(new TypeError("hi"))),
          returnedNonError: () => assert.assertThrows(throwing("s")),
          wrongClass: () => assert.assertThrows(throwing(new TypeError("hi")), RangeError),
          rightClass: () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "h"),
          wrongText: () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "zz"),
          wrongTextWithMessage: () => assert.assertThrows(throwing(new TypeError("hi")), TypeError, "zz", "m"),
          nonErrorWithClass: () => assert.assertThrows(throwing("s"), Error),
          rejectsNone: () => assert.assertRejects(async () => 1),
          rejectsSyncThrow: () => assert.assertRejects(throwing(new Error("x"))),
          rejectsNoPromise: () => assert.assertRejects(() => 1, "m"),
          rejectsReturned: () => assert.assertRejects(rejecting(new TypeError("t"))),
          rejectsWrongClass: () => assert.assertRejects(rejecting(new TypeError("t")), RangeError),
          rejectsNonError: () => assert.assertRejects(rejecting("s"), Error),
          rejectsRightClass: () => assert.assertRejects(rejecting(new TypeError("t")), TypeError, "t", "m"),
          rejectsThenable: () => assert.assertRejects(() => ({ then: (_, reject) => reject(new Error("th")) })),
        };
        for (const [name, run] of Object.entries(cases)) await attempt(name, run);
        const error = new RangeError("same");
        lines.push(`same error => ${assert.assertThrows(throwing(error)) === error} ${await assert.assertRejects(rejecting(error)) === error}`);
        const thrown = assert.assertThrows(throwing(error), RangeError);
        lines.push(`error class => ${thrown instanceof assert.AssertionError} ${thrown === error}`);
        const failure = assert.assertThrows(() => assert.fail("m"), assert.AssertionError, "m");
        lines.push(`assertion error => ${failure.name} ${failure instanceof Error} ${failure.cause}`);
        lines.push(`cause => ${new assert.AssertionError("x", { cause: "c" }).cause}`);
        "#,
    )
    .await;

    assert_eq!(
        lines,
        [
            "none => AssertionError: Expected function to throw.",
            "noneWithMessage => AssertionError: Expected function to throw: m",
            "returned => ok TypeError: hi",
            "returnedNonError => ok s",
            r#"wrongClass => AssertionError: Expected error to be instance of "RangeError", but was "TypeError"."#,
            "rightClass => ok TypeError: hi",
            r#"wrongText => AssertionError: Expected error message to include "zz", but got "hi"."#,
            r#"wrongTextWithMessage => AssertionError: Expected error message to include "zz", but got "hi": m"#,
            "nonErrorWithClass => AssertionError: A non-Error object was thrown.",
            "rejectsNone => AssertionError: Expected function to reject.",
            "rejectsSyncThrow => AssertionError: Function throws when expected to reject.",
            "rejectsNoPromise => AssertionError: Function throws when expected to reject: m",
            "rejectsReturned => ok TypeError: t",
            r#"rejectsWrongClass => AssertionError: Expected error to be instance of "RangeError", but was "TypeError"."#,
            "rejectsNonError => AssertionError: A non-Error object was rejected.",
            "rejectsRightClass => ok TypeError: t",
            "rejectsThenable => ok Error: th",
            "same error => true true",
            "error class => false true",
            "assertion error => AssertionError true undefined",
            "cause => c",
        ]
    );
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
        const cases = [
          ["nan", NaN, NaN],
          ["zero", 0, -0],
          ["primitive types", 1, "1"],
          ["object", { a: 1 }, { a: 1 }],
          ["object diff", { a: 1 }, { a: 2 }],
          ["null prototype", Object.create(null), {}],
          ["class", new (class A {})(), {}],
          ["date", new Date(1), new Date(1)],
          ["date diff", new Date(1), new Date(2)],
          ["date nan", new Date(NaN), new Date(NaN)],
          ["typed", new Uint8Array([1, 2]), new Uint8Array([1, 2])],
          ["typed diff", new Uint8Array([1, 2]), new Uint8Array([1, 3])],
          ["typed type", new Uint8Array([1]), new Int8Array([1])],
          ["buffer", new Uint8Array([1]).buffer, new Uint8Array([1]).buffer],
          ["buffer diff", new Uint8Array([1]).buffer, new Uint8Array([2]).buffer],
          ["map", new Map([[1, { a: 1 }]]), new Map([[1, { a: 1 }]])],
          ["map diff", new Map([[1, 1]]), new Map([[1, 2]])],
          ["map object key", new Map([[{ k: 1 }, 1]]), new Map([[{ k: 1 }, 1]])],
          ["map object key diff", new Map([[{ k: 1 }, 1]]), new Map([[{ k: 2 }, 1]])],
          ["set", new Set([1, 2]), new Set([2, 1])],
          ["set diff", new Set([1]), new Set([2])],
          ["set object", new Set([{ a: 1 }]), new Set([{ a: 1 }])],
          ["weak ref", new WeakRef(targets[0]), new WeakRef(targets[1])],
          ["cycle", loop, same],
          ["symbol key", { [Symbol.for("s")]: 1 }, { [Symbol.for("s")]: 1 }],
          ["symbol key diff", { [Symbol.for("s")]: 1 }, { [Symbol.for("s")]: 2 }],
          ["undefined key", { a: undefined }, {}],
          ["array", [1, [2]], [1, [2]]],
          ["array diff", [1, 2], [1, 2, 3]],
          ["regexp", /a/g, /a/g],
          ["regexp diff", /a/g, /b/g],
          ["function", () => 1, () => 1],
        ];
        for (const [name, left, right] of cases) lines.push(`${name} => ${assert.equal(left, right)}`);
        for (const [name, Weak] of [["weak map", WeakMap], ["weak set", WeakSet]]) {
          lines.push(`${name} => ${await Promise.resolve().then(() => assert.equal(new Weak(), new Weak())).catch(text)}`);
        }
        "#,
    )
    .await;

    let results = [
        ("nan", true),
        ("zero", true),
        ("primitive types", false),
        ("object", true),
        ("object diff", false),
        ("null prototype", true),
        ("class", false),
        ("date", true),
        ("date diff", false),
        ("date nan", true),
        ("typed", true),
        ("typed diff", false),
        ("typed type", false),
        ("buffer", true),
        ("buffer diff", false),
        ("map", true),
        ("map diff", false),
        ("map object key", true),
        ("map object key diff", false),
        ("set", true),
        ("set diff", false),
        ("set object", true),
        ("weak ref", true),
        ("cycle", true),
        ("symbol key", true),
        ("symbol key diff", false),
        ("undefined key", false),
        ("array", true),
        ("array diff", false),
        ("regexp", true),
        ("regexp diff", false),
        ("function", false),
    ];
    let mut expected: Vec<String> = results
        .iter()
        .map(|(name, result)| format!("{name} => {result}"))
        .collect();
    expected.push("weak map => TypeError: Cannot compare WeakMap instances".to_owned());
    expected.push("weak set => TypeError: Cannot compare WeakSet instances".to_owned());
    assert_eq!(lines, expected);
}
