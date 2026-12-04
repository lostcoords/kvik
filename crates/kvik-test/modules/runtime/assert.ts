// The code of the public module `kvik:assert`. Its declaration is `types/assert.d.ts`, and `type-tests/modules.ts` compares the two.
// Source: `@std/assert` 1.0.19 (MIT license, the Deno authors). A failure of `assertEquals` shows the path of the first difference in place of a diff.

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
          // A key of a map can be a reference, so two keys are equal when they are deeply equal.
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

/** The text of `value` in a failure, with no limit. */
function inspect(value: unknown): string {
  if (typeof value === "string") return JSON.stringify(value);
  if (typeof value === "bigint") return `${value}n`;
  if (Object.is(value, -0)) return "-0";
  if (typeof value !== "object" || value === null) return String(value);
  try {
    return JSON.stringify(value, (_key, item: unknown) => {
      if (item instanceof Map) return { Map: [...item] };
      if (item instanceof Set) return { Set: [...item] };
      if (item instanceof RegExp) return String(item);
      if (item instanceof Error) return `${item.name}: ${item.message}`;
      if (item instanceof TypedArray) return Array.from(item);
      return typeof item === "bigint" ? `${item}n` : item;
    });
  } catch {
    // A cycle is the likely cause.
    return Object.prototype.toString.call(value);
  }
}

/** The most characters of a value in the line of a difference. */
const SHOWN = 200;

/** A short text of `value` for the line of a difference. */
function show(value: unknown): string {
  const text = inspect(value);
  return text.length > SHOWN ? `${text.slice(0, SHOWN)}…` : text;
}

/** The path of the key `key` below `path`. */
function child(path: string, key: string | number | symbol): string {
  if (typeof key !== "string") return `${path}[${String(key)}]`;
  if (/^(0|[1-9]\d*)$/.test(key)) return `${path}[${key}]`;
  return /^[A-Za-z_$][\w$]*$/.test(key) ? `${path}.${key}` : `${path}[${JSON.stringify(key)}]`;
}

/** The line for the value at `path`. `expected` and `got` are texts. */
function line(path: string, expected: string, got: string): string {
  return `at ${path === "" ? "the value" : path}: expected ${expected}, got ${got}`;
}

/** The line for a value at `path` that differs from its expected value. */
function leaf(path: string, expected: unknown, actual: unknown): string {
  return line(path, show(expected), show(actual));
}

/**
 * The first difference between `actual` and `expected` below `path`, as a line.
 * Call it only when `equal(actual, expected)` is `false`. It asks `equal` about each child, so it follows the same rules.
 * `trail` holds the objects above, so a cycle ends the search.
 */
function difference(actual: unknown, expected: unknown, path: string, trail: ReadonlySet<unknown>): string {
  if (typeof actual !== "object" || actual === null || typeof expected !== "object" || expected === null) {
    return leaf(path, expected, actual);
  }
  if (!prototypesEqual(actual, expected)) return line(path, show(expected), `${show(actual)} (another prototype)`);
  if (trail.has(actual) || actual instanceof Date || STRING_COMPARABLE.has(Object.getPrototypeOf(actual))) {
    return leaf(path, expected, actual);
  }
  const next = new Set(trail).add(actual);

  const items = itemsOf(actual);
  const wanted = itemsOf(expected);
  if (items && wanted) {
    if (items.length !== wanted.length) return line(path, `${wanted.length} items`, String(items.length));
    for (let index = 0; index < wanted.length; index += 1) {
      if (!sameValueZero(items[index], wanted[index])) return leaf(child(path, index), wanted[index], items[index]);
    }
  } else if (actual instanceof WeakRef && expected instanceof WeakRef) {
    return difference(actual.deref(), expected.deref(), `${path}.deref()`, next);
  } else if (actual instanceof Map && expected instanceof Map) {
    return differenceOfMaps(actual, expected, path, next);
  } else if (actual instanceof Set && expected instanceof Set) {
    if (actual.size !== expected.size) return line(path, `${expected.size} values`, String(actual.size));
    for (const value of expected) {
      // A value that is an object can equal an item that is another object.
      if (![...actual].some((item) => equal(item, value))) return line(path, `the value ${show(value)}`, "none");
    }
  } else {
    if (Array.isArray(expected) && Array.isArray(actual) && actual.length !== expected.length) {
      return line(path, `${expected.length} items`, String(actual.length));
    }
    for (const key of comparedKeys(actual, expected)) {
      const at = child(path, key);
      const actualValue = Reflect.get(actual, key);
      const expectedValue = Reflect.get(expected, key);
      if (key in expected && !(key in actual)) return line(at, show(expectedValue), "no key");
      if (key in actual && !(key in expected)) return line(at, "no key", show(actualValue));
      if (!equal(actualValue, expectedValue)) return difference(actualValue, expectedValue, at, next);
    }
  }
  return leaf(path, expected, actual);
}

function differenceOfMaps(
  actual: Map<unknown, unknown>,
  expected: Map<unknown, unknown>,
  path: string,
  trail: ReadonlySet<unknown>,
): string {
  if (actual.size !== expected.size) return line(path, `${expected.size} entries`, String(actual.size));
  for (const [key, value] of expected) {
    const at = `${path}.get(${show(key)})`;
    // A key that is an object can equal a key that is another object.
    const values = isPrimitive(key)
      ? actual.has(key)
        ? [actual.get(key)]
        : []
      : [...actual].flatMap(([actualKey, actualValue]) => (equal(actualKey, key) ? [actualValue] : []));
    if (values.length === 0) return line(at, show(value), "no entry");
    if (!values.some((actualValue) => equal(actualValue, value))) return difference(values[0], value, at, trail);
  }
  return leaf(path, expected, actual);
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
  throw new AssertionError(`Values are not equal${suffixOf(message)}\n${difference(actual, expected, "", new Set())}`);
}

/** Throw an `AssertionError` when `actual` and `expected` are deeply equal. */
export function assertNotEquals<T>(actual: T, expected: T, message?: string): void {
  if (!equal(actual, expected)) return;
  throw new AssertionError(`Expected actual: ${inspect(actual)} not to be: ${inspect(expected)}${suffixOf(message)}`);
}

/** Throw an `AssertionError` when `Object.is(actual, expected)` is `false`. */
export function assertStrictEquals<T>(actual: unknown, expected: T, message?: string): asserts actual is T {
  if (Object.is(actual, expected)) return;
  const actualText = inspect(actual);
  if (actualText === inspect(expected)) {
    throw new AssertionError(
      `Values have the same structure but are not reference-equal${suffixOf(message)}\n\n    ${actualText.replaceAll("\n", "\n    ")}\n`,
    );
  }
  throw new AssertionError(`Values are not strictly equal${suffixOf(message)}\n${leaf("", expected, actual)}`);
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
    `Expected actual: "${inspect(actual)}" to include: "${inspect(expected)}"${suffixOf(message)}\nmissing: ${inspect(missing)}`,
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
  } catch {
    // A function that throws and does not return a promise fails the same way as one that returns a value.
  }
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
