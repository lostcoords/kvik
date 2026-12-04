// Source: https://jsr.io/@std/assert@1.0.19 (MIT license, the Deno authors).

import { buildMessage, diff, diffStr } from "kvik:internal/test/diff";
import { inspect } from "kvik:internal/web/inspect";

/** An error class that has no checked constructor arguments. */
type ErrorClass<E extends Error> = abstract new (...args: never[]) => E;

/** The error of a failed assertion. */
export class AssertionError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = "AssertionError";
  }
}

/** The end of the text of a failure: the message of the caller, or a period. */
function suffixOf(message: string | undefined): string {
  return message ? `: ${message}` : ".";
}

function isPrimitive(value: unknown): value is string | number | boolean | bigint | symbol | null | undefined {
  return (
    typeof value === "string" ||
    typeof value === "number" ||
    typeof value === "boolean" ||
    typeof value === "bigint" ||
    typeof value === "symbol" ||
    value == null
  );
}

const TypedArray: abstract new () => ArrayLike<unknown> = Object.getPrototypeOf(Uint8Array);

/** The prototypes whose instances `String(instance)` compares exactly. The list is not complete. */
const STRING_COMPARABLE = new Set<unknown>([RegExp.prototype, URL.prototype, URLSearchParams.prototype]);

/** `a === b` or `Object.is(a, b)`: `0` equals `-0`, and `NaN` equals `NaN`. */
function sameValueZero(a: unknown, b: unknown): boolean {
  return a === b || Object.is(a, b);
}

function prototypesEqual(a: object, b: object): boolean {
  const first = Object.getPrototypeOf(a);
  const second = Object.getPrototypeOf(b);
  return (
    first === second ||
    (first === Object.prototype && second === null) ||
    (first === null && second === Object.prototype)
  );
}

function ownKeys(value: object): (string | symbol)[] {
  return [...Object.getOwnPropertyNames(value), ...Object.getOwnPropertySymbols(value)];
}

/** The own keys of `value` and of each prototype below `Object.prototype` and `Array.prototype`. */
function getKeysDeep(value: object | null): Set<string | symbol> {
  const keys = new Set<string | symbol>();
  let current = value;
  while (current !== Object.prototype && current !== Array.prototype && current != null) {
    for (const key of ownKeys(current)) keys.add(key);
    current = Object.getPrototypeOf(current);
  }
  return keys;
}

/** The keys that `equal` compares in two objects that are not collections. */
function comparedKeys(a: object, b: object): Iterable<string | symbol> {
  const prototype = Object.getPrototypeOf(a);
  if (prototype === null || prototype === Object.prototype || prototype === Array.prototype) {
    return ownKeys({ ...a, ...b });
  }
  return getKeysDeep(a).union(getKeysDeep(b));
}

/** The items of a typed array, or the bytes of a buffer. Another value has none. */
function itemsOf(value: object): ArrayLike<unknown> | undefined {
  if (value instanceof TypedArray) return value;
  if (value instanceof ArrayBuffer || value instanceof SharedArrayBuffer) return new Uint8Array(value);
  return undefined;
}

function sameItems(a: ArrayLike<unknown>, b: ArrayLike<unknown>): boolean {
  if (a.length !== b.length) return false;
  for (let index = 0; index < b.length; index += 1) {
    if (!sameValueZero(a[index], b[index])) return false;
  }
  return true;
}

/**
 * Deep equality comparison of `@std/assert`: `true` when `a` and `b` are deeply equal.
 * A value that only an async call reads, or a function, compares by reference.
 * Throws a `TypeError` for a `WeakMap` or a `WeakSet`.
 */
export function equal(a: unknown, b: unknown): boolean {
  const seen = new Map<unknown, unknown>();
  return (function compare(a: unknown, b: unknown): boolean {
    if (sameValueZero(a, b)) return true;
    if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;

    if (a instanceof Date && b instanceof Date) return Object.is(a.getTime(), b.getTime());
    if (!prototypesEqual(a, b)) return false;
    const items = itemsOf(a);
    const otherItems = itemsOf(b);
    if (items && otherItems) return sameItems(items, otherItems);
    if (a instanceof WeakMap) throw new TypeError("Cannot compare WeakMap instances");
    if (a instanceof WeakSet) throw new TypeError("Cannot compare WeakSet instances");
    if (a instanceof WeakRef && b instanceof WeakRef) return compare(a.deref(), b.deref());
    if (seen.get(a) === b) return true;
    if (Object.keys(a).length !== Object.keys(b).length) return false;
    seen.set(a, b);

    if ((a instanceof Set || a instanceof Map) && (b instanceof Set || b instanceof Map)) {
      if (a.size !== b.size) return false;

      const aKeys = [...a.keys()];
      if (aKeys.every(isPrimitive)) {
        if (a instanceof Set) return aKeys.every((key) => b.has(key));
        return [...a].every(([key, value]) => b instanceof Map && b.has(key) && compare(value, b.get(key)));
      }

      let unmatchedEntries = a.size;
      for (const [aKey, aValue] of a.entries()) {
        for (const [bKey, bValue] of b.entries()) {
          if (!compare(aKey, bKey)) continue;
          if ((aKey === aValue && bKey === bValue) || compare(aValue, bValue)) {
            unmatchedEntries -= 1;
            break;
          }
        }
      }
      return unmatchedEntries === 0;
    }

    if (STRING_COMPARABLE.has(Object.getPrototypeOf(a))) return String(a) === String(b);
    for (const key of comparedKeys(a, b)) {
      if (!compare(Reflect.get(a, key), Reflect.get(b, key))) return false;
      if (key in a !== key in b) return false;
    }
    return true;
  })(a, b);
}

/**
 * The text of `value` in a failure, as `format` of std gives it: `Deno.inspect` with the options of std.
 *
 * @param value The value.
 * @returns The text.
 */
function format(value: unknown): string {
  return inspect(value, {
    depth: Number.POSITIVE_INFINITY,
    sorted: true,
    trailingComma: true,
    compact: false,
    iterableLimit: Number.POSITIVE_INFINITY,
    getters: true,
    strAbbreviateSize: Number.POSITIVE_INFINITY,
  });
}

/**
 * The diff of `actual` and `expected`, as std adds it to a failure: by the lines of two strings, or else by the lines
 * of their texts.
 *
 * @param actual The actual value.
 * @param expected The expected value.
 * @returns The text of the diff.
 */
function diffMessage(actual: unknown, expected: unknown): string {
  const stringDiff = typeof actual === "string" && typeof expected === "string";
  const results = stringDiff
    ? diffStr(actual, expected)
    : diff(format(actual).split("\n"), format(expected).split("\n"));
  return buildMessage(results, stringDiff).join("\n");
}

/** Throw an `AssertionError` with `message` when `expr` is falsy. */
export function assert(expr: unknown, message = ""): asserts expr {
  if (!expr) throw new AssertionError(message);
}

/** Throw an `AssertionError` with `message` when `expr` is truthy. */
export function assertFalse(expr: unknown, message = ""): asserts expr is false | 0 | 0n | "" | null | undefined {
  if (expr) throw new AssertionError(message);
}

/** Throw an `AssertionError` when `actual` and `expected` are not deeply equal. */
export function assertEquals<T>(actual: T, expected: T, message?: string): void {
  if (equal(actual, expected)) return;
  throw new AssertionError(`Values are not equal${suffixOf(message)}\n${diffMessage(actual, expected)}`);
}

/** Throw an `AssertionError` when `actual` and `expected` are deeply equal. */
export function assertNotEquals<T>(actual: T, expected: T, message?: string): void {
  if (!equal(actual, expected)) return;
  throw new AssertionError(`Expected actual: ${format(actual)} not to be: ${format(expected)}${suffixOf(message)}`);
}

/** Throw an `AssertionError` when `Object.is(actual, expected)` is `false`. */
export function assertStrictEquals<T>(actual: unknown, expected: T, message?: string): asserts actual is T {
  if (Object.is(actual, expected)) return;
  const actualText = format(actual);
  if (actualText === format(expected)) {
    throw new AssertionError(
      `Values have the same structure but are not reference-equal${suffixOf(message)}\n\n    ${actualText.replaceAll("\n", "\n    ")}\n`,
    );
  }
  throw new AssertionError(`Values are not strictly equal${suffixOf(message)}\n${diffMessage(actual, expected)}`);
}

/** Throw an `AssertionError` when `actual` is `null` or `undefined`. */
export function assertExists<T>(actual: T, message?: string): asserts actual is NonNullable<T> {
  if (actual === undefined || actual === null) {
    throw new AssertionError(`Expected actual: "${actual}" to not be null or undefined${suffixOf(message)}`);
  }
}

/** Throw an `AssertionError` when `actual` is not an instance of `expectedType`. */
export function assertInstanceOf<T extends abstract new (...args: never[]) => unknown>(
  actual: unknown,
  expectedType: T,
  message = "",
): asserts actual is InstanceType<T> {
  if (actual instanceof expectedType) return;

  const expectedName = expectedType.name;
  const actualName =
    actual === null ? "null" : typeof actual === "object" ? (actual.constructor?.name ?? "Object") : typeof actual;
  let detail = ` but was "${actualName}"`;
  if (expectedName === actualName) detail = "";
  else if (actualName === "function") detail = " but was not an instanced object";
  throw new AssertionError(`Expected object to be an instance of "${expectedName}"${detail}${suffixOf(message)}`);
}

/** Throw an `AssertionError` when `expected` does not match `actual`. */
export function assertMatch(actual: string, expected: RegExp, message?: string): void {
  if (expected.test(actual)) return;
  throw new AssertionError(`Expected actual: "${actual}" to match: "${expected}"${suffixOf(message)}`);
}

/** Throw an `AssertionError` when `actual` does not contain `expected`. */
export function assertStringIncludes(actual: string, expected: string, message?: string): void {
  if (actual.includes(expected)) return;
  throw new AssertionError(`Expected actual: "${actual}" to contain: "${expected}"${suffixOf(message)}`);
}

/** Throw an `AssertionError` when `actual` lacks a value of `expected`. An object value matches by deep equality. */
export function assertArrayIncludes<T>(
  actual: ArrayLike<T> & object,
  expected: ArrayLike<T> & object,
  message?: string,
): void {
  const candidates = Array.from(actual);
  const missing = Array.from(expected).filter((item) => !candidates.some((candidate) => equal(item, candidate)));
  if (missing.length === 0) return;
  throw new AssertionError(
    `Expected actual: "${format(actual)}" to include: "${format(expected)}"${suffixOf(message)}\nmissing: ${format(missing)}`,
  );
}

/** The pattern of an ANSI escape sequence, from `@std/internal` `styles`. */
const ANSI_PATTERN = new RegExp(
  [
    "[\\u001B\\u009B][[\\]()#;?]*(?:(?:(?:(?:;[-a-zA-Z\\d\\/#&.:=?%@~_]+)*|[a-zA-Z\\d]+(?:;[-a-zA-Z\\d\\/#&.:=?%@~_]*)*)?\\u0007)",
    "(?:(?:\\d{1,4}(?:;\\d{0,4})*)?[\\dA-PR-TXZcf-nq-uy=><~]))",
  ].join("|"),
  "g",
);

/** Throw an `AssertionError` when `error` is not an `Error`, or is not an instance of `errorClass`, or its message lacks `messageMatches`. */
export function assertIsError<E extends Error = Error>(
  error: unknown,
  errorClass?: ErrorClass<E>,
  messageMatches?: string | RegExp,
  message?: string,
): asserts error is E {
  const suffix = suffixOf(message);
  if (!(error instanceof Error)) {
    throw new AssertionError(`Expected "error" to be an Error object${suffix}`);
  }
  if (errorClass && !(error instanceof errorClass)) {
    throw new AssertionError(
      `Expected error to be instance of "${errorClass.name}", but was "${error.constructor?.name}"${suffix}`,
    );
  }
  if (!messageMatches) return;
  const text = error.message.replace(ANSI_PATTERN, "");
  const matches =
    typeof messageMatches === "string"
      ? text.includes(messageMatches.replace(ANSI_PATTERN, ""))
      : messageMatches.test(text);
  if (!matches) {
    const expected = typeof messageMatches === "string" ? JSON.stringify(messageMatches) : String(messageMatches);
    throw new AssertionError(
      `Expected error message to include ${expected}, but got ${JSON.stringify(error.message)}${suffix}`,
    );
  }
}

/** `true` for `Error` and for each class that extends it. */
function isErrorClass(value: ErrorClass<Error>): boolean {
  return value.prototype instanceof Error || value.prototype === Error.prototype;
}

/** Run `fn` and return the error that it throws. Throw an `AssertionError` when it does not throw. */
export function assertThrows(fn: () => unknown, message?: string): unknown;
/** Run `fn` and return the error that it throws. Check its class and its message too. */
export function assertThrows<E extends Error = Error>(
  fn: () => unknown,
  errorClass: ErrorClass<E>,
  messageIncludes?: string,
  message?: string,
): E;
export function assertThrows(
  fn: () => unknown,
  errorClassOrMessage?: ErrorClass<Error> | string,
  messageIncludesOrMessage?: string,
  message?: string,
): unknown {
  let errorClass: ErrorClass<Error> | undefined;
  let messageIncludes: string | undefined;
  if (typeof errorClassOrMessage === "string") {
    message = errorClassOrMessage;
  } else if (errorClassOrMessage === undefined || isErrorClass(errorClassOrMessage)) {
    errorClass = errorClassOrMessage;
    messageIncludes = messageIncludesOrMessage;
  } else {
    message = messageIncludesOrMessage;
  }
  const suffix = suffixOf(message);
  try {
    fn();
  } catch (error) {
    if (errorClass) {
      if (!(error instanceof Error)) throw new AssertionError(`A non-Error object was thrown${suffix}`);
      assertIsError(error, errorClass, messageIncludes, message);
    }
    return error;
  }
  throw new AssertionError(`Expected function to throw${suffix}`);
}

/** Run `fn` and return the error that its promise rejects with. Throw an `AssertionError` when it does not reject. */
export function assertRejects(fn: () => PromiseLike<unknown>, message?: string): Promise<unknown>;
/** Run `fn` and return the error that its promise rejects with. Check its class and its message too. */
export function assertRejects<E extends Error = Error>(
  fn: () => PromiseLike<unknown>,
  errorClass: ErrorClass<E>,
  messageIncludes?: string,
  message?: string,
): Promise<E>;
export async function assertRejects(
  fn: () => PromiseLike<unknown>,
  errorClassOrMessage?: ErrorClass<Error> | string,
  messageIncludesOrMessage?: string,
  message?: string,
): Promise<unknown> {
  let errorClass: ErrorClass<Error> | undefined;
  let messageIncludes: string | undefined;
  if (typeof errorClassOrMessage === "string") {
    message = errorClassOrMessage;
  } else if (errorClassOrMessage === undefined || isErrorClass(errorClassOrMessage)) {
    errorClass = errorClassOrMessage;
    messageIncludes = messageIncludesOrMessage;
  }
  const suffix = suffixOf(message);

  let promise: PromiseLike<unknown> | undefined;
  try {
    promise = fn();
  } catch {}
  if (typeof promise !== "object" || promise === null || typeof promise.then !== "function") {
    throw new AssertionError(`Function throws when expected to reject${suffix}`);
  }
  try {
    await promise;
  } catch (error) {
    if (errorClass) {
      if (!(error instanceof Error)) throw new AssertionError(`A non-Error object was rejected${suffix}`);
      assertIsError(error, errorClass, messageIncludes, message);
    }
    return error;
  }
  throw new AssertionError(`Expected function to reject${suffix}`);
}

/** Throw an `AssertionError` at once. */
export function fail(message?: string): never {
  throw new AssertionError(`Failed assertion${suffixOf(message)}`);
}

/** Throw an `AssertionError` for code that must not run. */
export function unreachable(message?: string): never {
  throw new AssertionError(`Unreachable${suffixOf(message)}`);
}
