/**
 * The values of the parity test of `inspect`. `generate.ts` writes what Node gives for each one to `expected.json`, and
 * `tests/inspect.rs` compares kvik with it.
 */

class Point {
  x: number;
  y: number;

  constructor(x: number, y: number) {
    this.x = x;
    this.y = y;
  }
}
class Empty {}
class Base {}
class Derived extends Base {}
class Named extends Error {
  override name = "Named";
}
class ConfigError extends Error {}
class Failure extends Error {}
class Odd extends TypeError {}
class Plain extends Error {}
Object.defineProperty(Plain, "name", { value: "E3" });

const CUSTOM = Symbol.for("nodejs.util.inspect.custom");

/** An object that `inspect` shows with the text or the value that `show` gives. */
function customInspect(
  show: (depth: number, options: { stylize: unknown }, inspect: (value: unknown, options?: unknown) => string) => unknown,
): object {
  return { [CUSTOM]: show };
}

class HasCustom {
  [CUSTOM](): string {
    return "<has custom>";
  }
}

const cyclic: Record<string, unknown> = { name: "self" };
cyclic.self = cyclic;
const pair: unknown[] = [1];
pair.push(pair);
const sparse = [1, , 3];
sparse.length = 6;
const withExtra = Object.assign([1, 2], { extra: true });
const nullProto = Object.assign(Object.create(null), { a: 1 });
const hidden = Object.defineProperty({ shown: 1 }, "hidden", { value: 2, enumerable: false });
const accessors = {
  get value() {
    return 42;
  },
  set value(_next: number) {},
  get only() {
    return { nested: true };
  },
  set write(_next: number) {},
};
const tagged = { [Symbol.toStringTag]: "Tag", a: 1 };
const symbolKey = { [Symbol("key")]: 1, [Symbol.iterator]: 2, normal: 3 };

/**
 * `error` with the fixed `stack`, so its text is the same in each engine.
 *
 * @param error The error.
 * @param stack The stack.
 * @returns The error.
 */
function withStack<T extends Error>(error: T, stack: string): T {
  return Object.defineProperty(error, "stack", { value: stack, writable: true, configurable: true });
}

/**
 * `error` without a stack, so its text is the same in each engine.
 *
 * @param error The error.
 * @returns The error.
 */
function withoutStack<T extends Error>(error: T): T {
  return Object.defineProperty(error, "stack", { value: undefined });
}

/** Each case: a name, and the function that gives its value. */
export const cases: [string, () => unknown][] = [
  ["undefined", () => undefined],
  ["null", () => null],
  ["true", () => true],
  ["number", () => 1.5],
  ["negative zero", () => -0],
  ["NaN", () => Number.NaN],
  ["infinity", () => Number.NEGATIVE_INFINITY],
  ["bigint", () => 10n],
  ["string", () => "text"],
  ["string with a double quote", () => 'say "hi"'],
  ["string with both quotes", () => `it's "x"`],
  ["string with all quotes", () => "a\"b'c`d"],
  ["string with escapes", () => "tab\there\nnew\u0001\u007f\\"],
  ["long string", () => "word ".repeat(30)],
  ["long string with lines", () => "first line of text\nsecond line of text\nthird line of some more text here ok"],
  ["symbol", () => Symbol("desc")],
  ["symbol with a space", () => Symbol("two words")],
  ["symbol without a description", () => Symbol()],
  ["well-known symbol", () => Symbol.iterator],
  ["empty object", () => ({})],
  ["object", () => ({ a: 1, b: "two", c: [3] })],
  ["nested object", () => ({ a: { b: { c: { d: { e: { f: 1 } } } } } })],
  ["keys that need quotes", () => ({ "a-b": 1, "2x": 2, ok_1: 3, __proto__x: 4, "": 5 })],
  ["number keys", () => ({ 2: "b", 1: "a", x: "x" })],
  ["long object", () => ({ alpha: "aaaaaaaaaa", beta: "bbbbbbbbbb", gamma: "cccccccccc", delta: "dddddddddd", epsilon: 1 })],
  ["empty array", () => []],
  ["array", () => [1, "two", null, undefined]],
  ["nested array", () => [[1, [2, [3, [4, [5, [6]]]]]]]],
  ["number array of 7", () => [1, 2, 3, 4, 5, 6, 7]],
  ["number array of 30", () => Array.from({ length: 30 }, (_, index) => index * 7)],
  ["string array of 26", () => Array.from({ length: 26 }, (_, index) => String.fromCharCode(97 + index).repeat(index % 5 + 1))],
  ["array of 120", () => Array.from({ length: 120 }, (_, index) => index)],
  ["sparse array", () => sparse],
  ["array with a property", () => withExtra],
  ["array of objects", () => [{ id: 1, name: "one" }, { id: 2, name: "two" }, { id: 3, name: "three" }]],
  ["class instance", () => new Point(1, 2)],
  ["empty class instance", () => new Empty()],
  ["null prototype", () => nullProto],
  ["hidden property", () => hidden],
  ["accessors", () => accessors],
  ["tagged object", () => tagged],
  ["symbol keys", () => symbolKey],
  ["cycle", () => cyclic],
  ["array cycle", () => pair],
  ["function", () => function named() {}],
  ["arrow function", () => () => 1],
  ["anonymous function", () => [function () {}][0]],
  ["async function", () => async function work() {}],
  ["generator function", () => function* steps() {}],
  ["async generator function", () => async function* flow() {}],
  ["function with a property", () => Object.assign(function tool() {}, { version: 2 })],
  ["class", () => Point],
  ["derived class", () => Derived],
  ["map", () => new Map<unknown, unknown>([["a", 1], [{ k: 1 }, [2]]])],
  ["empty map", () => new Map()],
  ["set", () => new Set([1, "two", { three: 3 }])],
  ["empty set", () => new Set()],
  ["weak map", () => new WeakMap()],
  ["weak set", () => new WeakSet()],
  ["date", () => new Date(0)],
  ["invalid date", () => new Date(Number.NaN)],
  ["regexp", () => /ab+c/gi],
  ["regexp with a property", () => Object.assign(/x/, { extra: 1 })],
  ["boxed number", () => new Number(3)],
  ["boxed string", () => new String("abc")],
  ["boxed boolean", () => new Boolean(false)],
  ["boxed bigint", () => Object(5n)],
  ["boxed symbol", () => Object(Symbol("s"))],
  ["uint8 array", () => new Uint8Array([1, 2, 3])],
  ["empty uint8 array", () => new Uint8Array()],
  ["float64 array", () => new Float64Array([1.5, -0, Number.NaN])],
  ["bigint64 array", () => new BigInt64Array([1n, -2n])],
  ["array buffer", () => new Uint8Array([0, 1, 255]).buffer],
  ["data view", () => new DataView(new ArrayBuffer(2))],
  ["fulfilled promise", () => Promise.resolve({ ok: 1 })],
  ["pending promise", () => new Promise(() => {})],
  ["object with a long array", () => ({ list: Array.from({ length: 10 }, (_, index) => index), name: "list" })],
  ["deep mixed", () => ({ users: [{ name: "Ann", tags: ["a", "b"], meta: { since: 2020 } }], total: 1 })],
  ["error without a stack", () => withoutStack(new Error("boom"))],
  ["type error without a stack", () => withoutStack(new TypeError("bad type"))],
  ["named error without a stack", () => withoutStack(new Named("custom"))],
  ["error with a code and without a stack", () => Object.assign(withoutStack(new Error("failed")), { code: "ENOENT" })],
  ["custom inspect with a text", () => ({ custom: customInspect(() => "<custom>") })],
  ["custom inspect in an array", () => [customInspect(() => "<custom>"), 1]],
  ["custom inspect on lines", () => ({ outer: { custom: customInspect(() => "a\nb") } })],
  ["custom inspect with an object", () => customInspect(() => ({ replaced: [1, 2] }))],
  [
    "custom inspect arguments",
    () => ({
      shown: customInspect((depth, options, inspect) => `${depth} ${typeof options.stylize} ${inspect({ a: [1] }, options)}`),
    }),
  ],
  ["custom inspect of a prototype", () => HasCustom.prototype],
  ["custom inspect of an instance", () => new HasCustom()],
  ["error with a fixed stack", () => withStack(new Error("boom"), "Error: boom\n    at work (file.js:1:2)")],
  ["error with a fixed stack and a code", () =>
    Object.assign(withStack(new Error("failed"), "Error: failed\n    at work (file.js:1:2)"), { code: "ENOENT" })],
  ["error with a cause", () => withoutStack(new Error("outer", { cause: withoutStack(new Error("inner")) }))],
  ["error with a value cause", () => withoutStack(new Error("outer", { cause: { code: 7 } }))],
  ["aggregate error", () => withoutStack(new AggregateError([withoutStack(new Error("one")), 2], "many"))],
  ["error in an object", () => ({ failure: withoutStack(new RangeError("range")) })],
  ["arguments", () => (function (..._: number[]) {
    // biome-ignore lint/complexity/noArguments: the case shows the arguments object.
    return arguments;
  })(1, 2)],
  ["array iterator", () => [1, 2][Symbol.iterator]()],
  ["deeper than the depth", () => ({ a: { b: { c: { d: { e: 1 } } } } })],
  ["map cycle", () => {
    const map = new Map<string, unknown>();
    map.set("self", map);
    return map;
  }],
  ["error subclass", () => withoutStack(new ConfigError("cfg"))],
  ["error subclass without the name", () => withoutStack(new Plain("e3"))],
  ["type error subclass", () => withoutStack(new Odd("odd"))],
  ["error subclass with a fixed stack", () => withStack(new Failure("failed"), "Error: failed\n    at work (file.js:1:2)")],
  ["error with a stack in an object", () => ({ e: withStack(new Error("real"), "Error: real\n    at work (file.js:1:2)") })],
  ["errors with stacks in an array", () => [withStack(new Error("one"), "Error: one\n    at a (f.js:1:1)"), 2]],
  ["error without a stack in an object", () => ({ a: withoutStack(new Error("l1\nl2")) })],
  ["error with a stack without frames", () => withStack(new Error("x"), "custom")],
  ["error subclass with a header stack", () => withStack(new ConfigError("ns"), "ConfigError: ns")],
  ["error with no name", () => withoutStack(Object.assign(new Error("r"), { name: undefined }))],
  ["error with an empty name", () => withoutStack(Object.assign(new Error("r"), { name: "" }))],
  ["flags and symbols in columns", () => ["🇯🇵", "🚀", "⭐", "❌", "x", "yy", "zzz"]],
  ["scripts in columns", () => ["สวัสดี", "नमस्ते", "שָׁלוֹם", "مَرْحَبًا", "a", "b", "c"]],
  ["wide strings in columns", () => ["日本語", "こんにちは", "中文", "한국어", "ab", "c", "テスト", "x"]],
  ["emoji in columns", () => ["😀", "a😀", "bb", "ccc", "d", "ee", "f😀g"]],
  ["url", () => new URL("https://u:p@a.com:81/p?q=1#h")],
  ["empty search params", () => new URLSearchParams()],
  ["search params", () => [new URLSearchParams("a=1&b=two")]],
  ["long search params", () => new URLSearchParams(Array.from({ length: 8 }, (_, index) => [`name${index}`, `value${index}`]))],
  ["object with many keys", () => Object.fromEntries(Array.from({ length: 30 }, (_, index) => [`key${index}`, index]))],
  ["nested arrays of strings", () => ({ list: Array.from({ length: 12 }, (_, index) => `item number ${index}`) })],
];
