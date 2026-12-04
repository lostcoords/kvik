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

const scope = globalThis as unknown as Record<string, unknown>;

/** `true` when the global `name` exists and `value` is an instance of it. A runtime can lack a global. */
function isInstanceOfGlobal(value: object, name: string): boolean {
  const candidate = scope[name];
  return typeof candidate === "function" && value instanceof candidate;
}

/** The prototype of the global class `name`, or `undefined` when the runtime has no such class. */
function globalPrototype(owner: unknown, name: string): unknown {
  const candidate = (owner as Record<string, unknown> | undefined)?.[name];
  return typeof candidate === "function" ? candidate.prototype : undefined;
}

const TEMPORAL_NAMES = [
  "Duration",
  "Instant",
  "PlainDate",
  "PlainDateTime",
  "PlainTime",
  "PlainYearMonth",
  "PlainMonthDay",
  "ZonedDateTime",
];

/** `true` for a prototype whose instances `String(instance)` compares exactly. The list is not complete. */
function isStringComparable(prototype: unknown): boolean {
  if (prototype === RegExp.prototype) return true;
  const known = [
    globalPrototype(scope.Intl, "Locale"),
    globalPrototype(scope, "URL"),
    globalPrototype(scope, "URLSearchParams"),
    ...TEMPORAL_NAMES.map((name) => globalPrototype(scope.Temporal, name)),
  ];
  return known.some((candidate) => candidate !== undefined && candidate === prototype);
}

function isKeyedCollection(value: unknown): value is Set<unknown> | Map<unknown, unknown> {
  return value instanceof Set || value instanceof Map;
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

function isBasicObjectOrArray(value: object): boolean {
  const prototype = Object.getPrototypeOf(value);
  return prototype === null || prototype === Object.prototype || prototype === Array.prototype;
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
  if (isBasicObjectOrArray(a)) return ownKeys({ ...a, ...b });
  return new Set([...getKeysDeep(a), ...getKeysDeep(b)]);
}

function isPrimitive(value: unknown): boolean {
  return (
    typeof value === "string" ||
    typeof value === "number" ||
    typeof value === "boolean" ||
    typeof value === "bigint" ||
    typeof value === "symbol" ||
    value == null
  );
}

const TypedArray = Object.getPrototypeOf(Uint8Array);

/** `a === b` or `Object.is(a, b)`: `0` equals `-0`, and `NaN` equals `NaN`. */
function sameValueZero(a: unknown, b: unknown): boolean {
  return a === b || Object.is(a, b);
}

function compareTypedArrays(a: ArrayLike<unknown>, b: ArrayLike<unknown>): boolean {
  if (a.length !== b.length) return false;
  for (let index = 0; index < b.length; index += 1) {
    if (!sameValueZero(a[index], b[index])) return false;
  }
  return true;
}

/** `true` for an `ArrayBuffer` and for a `SharedArrayBuffer`, when the runtime has one. */
function isBuffer(value: object): value is ArrayBuffer | SharedArrayBuffer {
  return value instanceof ArrayBuffer || isInstanceOfGlobal(value, "SharedArrayBuffer");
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
    if (isPrimitive(a) || isPrimitive(b)) return false;

    if (a instanceof Date && b instanceof Date) {
      return Object.is(a.getTime(), b.getTime());
    }
    if (a && typeof a === "object" && b && typeof b === "object") {
      if (!prototypesEqual(a, b)) return false;
      if (a instanceof TypedArray) return compareTypedArrays(a as ArrayLike<unknown>, b as ArrayLike<unknown>);
      if (isBuffer(a)) return compareTypedArrays(new Uint8Array(a), new Uint8Array(b as ArrayBuffer));
      if (isInstanceOfGlobal(a, "WeakMap")) throw new TypeError("Cannot compare WeakMap instances");
      if (isInstanceOfGlobal(a, "WeakSet")) throw new TypeError("Cannot compare WeakSet instances");
      if (isInstanceOfGlobal(a, "WeakRef")) {
        return compare((a as WeakRef<WeakKey>).deref(), (b as WeakRef<WeakKey>).deref());
      }
      if (seen.get(a) === b) return true;
      if (Object.keys(a).length !== Object.keys(b).length) return false;
      seen.set(a, b);
      if (isKeyedCollection(a) && isKeyedCollection(b)) {
        if (a.size !== b.size) return false;

        const aKeys = [...a.keys()];
        if (aKeys.every(isPrimitive)) {
          if (a instanceof Set) return aKeys.every((key) => b.has(key));
          for (const key of aKeys) {
            if (!b.has(key) || !compare(a.get(key), (b as Map<unknown, unknown>).get(key))) return false;
          }
          return true;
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

      if (!isBasicObjectOrArray(a) && isStringComparable(Object.getPrototypeOf(a))) return String(a) === String(b);
      const record = a as Record<string | symbol, unknown>;
      const other = b as Record<string | symbol, unknown>;
      for (const key of comparedKeys(a, b)) {
        if (!compare(record[key], other[key])) return false;
        if ((key in a && !(key in b)) || (key in b && !(key in a))) return false;
      }
      return true;
    }
    return false;
  })(a, b);
}

/** The most characters of a value in a failure. */
const SHOWN = 200;

/** The text of `value` in a failure, with no limit. */
function inspect(value: unknown): string {
  if (typeof value === "string") return JSON.stringify(value);
  if (typeof value === "number") return Object.is(value, -0) ? "-0" : String(value);
  if (typeof value !== "object" || value === null) return String(value);
  try {
    return JSON.stringify(value, (_key, item: unknown) => {
      if (item instanceof Map) return { Map: [...item] };
      if (item instanceof Set) return { Set: [...item] };
      if (item instanceof RegExp) return String(item);
      if (item instanceof Error) return `${item.name}: ${item.message}`;
      if (ArrayBuffer.isView(item) && !(item instanceof DataView)) return [...(item as unknown as Uint8Array)];
      return typeof item === "bigint" ? `${item}n` : item;
    });
  } catch {
    return Object.prototype.toString.call(value);
  }
}

/** A short text of `value` for a failure. */
function show(value: unknown): string {
  const text = inspect(value);
  return text.length > SHOWN ? `${text.slice(0, SHOWN)}…` : text;
}

/** The path of the key `key` below `path`. */
function child(path: string, key: string | symbol): string {
  if (typeof key === "symbol") return `${path}[${String(key)}]`;
  if (/^(0|[1-9]\d*)$/.test(key)) return `${path}[${key}]`;
  return /^[A-Za-z_$][\w$]*$/.test(key) ? `${path}.${key}` : `${path}[${JSON.stringify(key)}]`;
}

/** The line for a value at `path` that differs from its expected value. */
function differ(path: string, expected: unknown, actual: unknown, note = ""): string {
  return `at ${path === "" ? "the value" : path}: expected ${show(expected)}, got ${show(actual)}${note}`;
}

/** The line for a count at `path` that differs from its expected count. */
function differCount(path: string, expected: number, actual: number, unit: string): string {
  return `at ${path === "" ? "the value" : path}: expected ${expected} ${unit}, got ${actual}`;
}

/**
 * The first difference between `actual` and `expected` below `path`, as a line.
 * Call it only when `equal(actual, expected)` is `false`. It asks `equal` about each child, so it follows the same rules.
 * `trail` holds the objects above, so a cycle ends the search.
 */
function difference(actual: unknown, expected: unknown, path: string, trail: ReadonlySet<unknown>): string {
  const here = differ(path, expected, actual);
  if (typeof actual !== "object" || actual === null || typeof expected !== "object" || expected === null) {
    return here;
  }
  if (!prototypesEqual(actual, expected)) return differ(path, expected, actual, " (another prototype)");
  if (trail.has(actual) || actual instanceof Date) return here;
  const next = new Set(trail).add(actual);

  if (actual instanceof TypedArray || isBuffer(actual)) {
    const items = actual instanceof TypedArray ? (actual as ArrayLike<unknown>) : new Uint8Array(actual as ArrayBuffer);
    const wanted =
      expected instanceof TypedArray ? (expected as ArrayLike<unknown>) : new Uint8Array(expected as ArrayBuffer);
    if (items.length !== wanted.length) return differCount(path, wanted.length, items.length, "items");
    for (let index = 0; index < wanted.length; index += 1) {
      if (!sameValueZero(items[index], wanted[index]))
        return differ(child(path, String(index)), wanted[index], items[index]);
    }
    return here;
  }
  if (isInstanceOfGlobal(actual, "WeakRef")) {
    const target = (actual as WeakRef<WeakKey>).deref();
    return difference(target, (expected as WeakRef<WeakKey>).deref(), `${path}.deref()`, next);
  }
  if (actual instanceof Map && expected instanceof Map) return differenceOfMaps(actual, expected, path, here, next);
  if (actual instanceof Set && expected instanceof Set) {
    if (actual.size !== expected.size) return differCount(path, expected.size, actual.size, "values");
    for (const value of expected) {
      // A value that is an object can equal an item that is another object.
      if (!actual.has(value) && ![...actual].some((item) => equal(item, value))) {
        return `at ${path === "" ? "the value" : path}: expected the value ${show(value)}, got none`;
      }
    }
    return here;
  }
  if (!isBasicObjectOrArray(actual) && isStringComparable(Object.getPrototypeOf(actual))) return here;

  if (Array.isArray(expected) && Array.isArray(actual) && actual.length !== expected.length) {
    return differCount(path, expected.length, actual.length, "items");
  }
  const record = actual as Record<string | symbol, unknown>;
  const wanted = expected as Record<string | symbol, unknown>;
  for (const key of comparedKeys(actual, expected)) {
    const at = child(path, key);
    if (key in expected && !(key in actual)) return `at ${at}: expected ${show(wanted[key])}, got no key`;
    if (key in actual && !(key in expected)) return `at ${at}: expected no key, got ${show(record[key])}`;
    if (!equal(record[key], wanted[key])) return difference(record[key], wanted[key], at, next);
  }
  return here;
}

function differenceOfMaps(
  actual: Map<unknown, unknown>,
  expected: Map<unknown, unknown>,
  path: string,
  here: string,
  trail: ReadonlySet<unknown>,
): string {
  if (actual.size !== expected.size) return differCount(path, expected.size, actual.size, "entries");
  for (const [key, value] of expected) {
    const at = `${path}.get(${show(key)})`;
    if (isPrimitive(key)) {
      if (!actual.has(key)) return `at ${at}: expected ${show(value)}, got no entry`;
      if (!equal(actual.get(key), value)) return difference(actual.get(key), value, at, trail);
      continue;
    }
    // A key that is an object can equal a key that is another object.
    const matches = [...actual].filter(([actualKey]) => equal(actualKey, key));
    if (matches.length === 0) return `at ${at}: expected ${show(value)}, got no entry`;
    const found = matches.some(([, actualValue]) => equal(actualValue, value));
    if (!found) return difference(matches[0]?.[1], value, at, trail);
  }
  return here;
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
  const suffix = message ? `: ${message}` : ".";
  throw new AssertionError(`Values are not equal${suffix}\n${difference(actual, expected, "", new Set())}`);
}

/** Throw an `AssertionError` when `actual` and `expected` are deeply equal. */
export function assertNotEquals<T>(actual: T, expected: T, message?: string): void {
  if (!equal(actual, expected)) return;
  const suffix = message ? `: ${message}` : ".";
  throw new AssertionError(`Expected actual: ${show(actual)} not to be: ${show(expected)}${suffix}`);
}

/** Throw an `AssertionError` when `Object.is(actual, expected)` is `false`. */
export function assertStrictEquals<T>(actual: unknown, expected: T, message?: string): asserts actual is T {
  if (Object.is(actual, expected)) return;
  const suffix = message ? `: ${message}` : ".";
  if (inspect(actual) === inspect(expected)) {
    const indented = show(actual)
      .split("\n")
      .map((line) => `    ${line}`)
      .join("\n");
    throw new AssertionError(`Values have the same structure but are not reference-equal${suffix}\n\n${indented}\n`);
  }
  throw new AssertionError(`Values are not strictly equal${suffix}\n${differ("", expected, actual)}`);
}

/** Throw an `AssertionError` when `actual` is `null` or `undefined`. */
export function assertExists<T>(actual: T, message?: string): asserts actual is NonNullable<T> {
  if (actual === undefined || actual === null) {
    const suffix = message ? `: ${message}` : ".";
    throw new AssertionError(`Expected actual: "${actual}" to not be null or undefined${suffix}`);
  }
}

/** Throw an `AssertionError` when `actual` is not an instance of `expectedType`. */
export function assertInstanceOf<T extends abstract new (...args: never[]) => unknown>(
  actual: unknown,
  expectedType: T,
  message = "",
): asserts actual is InstanceType<T> {
  if (actual instanceof expectedType) return;

  const suffix = message ? `: ${message}` : ".";
  const expectedName = expectedType.name;

  let actualName: string;
  if (actual === null) {
    actualName = "null";
  } else if (actual === undefined) {
    actualName = "undefined";
  } else if (typeof actual === "object") {
    actualName = actual.constructor?.name ?? "Object";
  } else {
    actualName = typeof actual;
  }

  if (expectedName === actualName) {
    throw new AssertionError(`Expected object to be an instance of "${expectedName}"${suffix}`);
  }
  if (actualName === "function") {
    throw new AssertionError(
      `Expected object to be an instance of "${expectedName}" but was not an instanced object${suffix}`,
    );
  }
  throw new AssertionError(`Expected object to be an instance of "${expectedName}" but was "${actualName}"${suffix}`);
}

/** Throw an `AssertionError` when `expected` does not match `actual`. */
export function assertMatch(actual: string, expected: RegExp, message?: string): void {
  if (expected.test(actual)) return;
  const suffix = message ? `: ${message}` : ".";
  throw new AssertionError(`Expected actual: "${actual}" to match: "${expected}"${suffix}`);
}

/** Throw an `AssertionError` when `actual` does not contain `expected`. */
export function assertStringIncludes(actual: string, expected: string, message?: string): void {
  if (actual.includes(expected)) return;
  const suffix = message ? `: ${message}` : ".";
  throw new AssertionError(`Expected actual: "${actual}" to contain: "${expected}"${suffix}`);
}

/** Throw an `AssertionError` when `actual` lacks a value of `expected`. An object value matches by deep equality. */
export function assertArrayIncludes<T>(
  actual: ArrayLike<T> & object,
  expected: ArrayLike<T> & object,
  message?: string,
): void {
  const missing: unknown[] = [];
  for (let index = 0; index < expected.length; index += 1) {
    const item = expected[index];
    let found = false;
    if (item === null || (typeof item !== "object" && typeof item !== "function")) {
      found = Array.prototype.includes.call(actual, item);
    } else {
      for (let other = 0; other < actual.length; other += 1) {
        if (equal(item, actual[other])) {
          found = true;
          break;
        }
      }
    }
    if (!found) missing.push(item);
  }
  if (missing.length === 0) return;

  const suffix = message ? `: ${message}` : ".";
  throw new AssertionError(
    `Expected actual: "${show(actual)}" to include: "${show(expected)}"${suffix}\nmissing: ${show(missing)}`,
  );
}

const ANSI_PATTERN = new RegExp(
  [
    "[\\u001B\\u009B][[\\]()#;?]*(?:(?:(?:(?:;[-a-zA-Z\\d\\/#&.:=?%@~_]+)*|[a-zA-Z\\d]+(?:;[-a-zA-Z\\d\\/#&.:=?%@~_]*)*)?\\u0007)",
    "(?:(?:\\d{1,4}(?:;\\d{0,4})*)?[\\dA-PR-TXZcf-nq-uy=><~]))",
  ].join("|"),
  "g",
);

function stripAnsiCode(text: string): string {
  return text.replace(ANSI_PATTERN, "");
}

/** Throw an `AssertionError` when `error` is not an `Error`, or is not an instance of `errorClass`, or its message lacks `messageMatches`. */
export function assertIsError<E extends Error = Error>(
  error: unknown,
  errorClass?: ErrorClass<E>,
  messageMatches?: string | RegExp,
  message?: string,
): asserts error is E {
  const suffix = message ? `: ${message}` : ".";
  if (!(error instanceof Error)) {
    throw new AssertionError(`Expected "error" to be an Error object${suffix}`);
  }
  if (errorClass && !(error instanceof errorClass)) {
    throw new AssertionError(
      `Expected error to be instance of "${errorClass.name}", but was "${error?.constructor?.name}"${suffix}`,
    );
  }
  let matches: boolean | undefined;
  if (typeof messageMatches === "string") {
    matches = stripAnsiCode(error.message).includes(stripAnsiCode(messageMatches));
  }
  if (messageMatches instanceof RegExp) {
    matches = messageMatches.test(stripAnsiCode(error.message));
  }
  if (messageMatches && !matches) {
    throw new AssertionError(
      `Expected error message to include ${
        messageMatches instanceof RegExp ? messageMatches.toString() : JSON.stringify(messageMatches)
      }, but got ${JSON.stringify(error?.message)}${suffix}`,
    );
  }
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
export function assertThrows<E extends Error = Error>(
  fn: () => unknown,
  errorClassOrMessage?: ErrorClass<E> | string,
  messageIncludesOrMessage?: string,
  message?: string,
): E | Error | unknown {
  let errorClass: ErrorClass<E> | undefined;
  let messageIncludes: string | undefined;
  let thrown: unknown;

  if (typeof errorClassOrMessage !== "string") {
    if (
      errorClassOrMessage === undefined ||
      errorClassOrMessage?.prototype instanceof Error ||
      errorClassOrMessage?.prototype === Error.prototype
    ) {
      errorClass = errorClassOrMessage;
      messageIncludes = messageIncludesOrMessage;
    } else {
      message = messageIncludesOrMessage;
    }
  } else {
    message = errorClassOrMessage;
  }
  let doesThrow = false;
  const suffix = message ? `: ${message}` : ".";
  try {
    fn();
  } catch (error) {
    if (errorClass) {
      if (error instanceof Error === false) {
        throw new AssertionError(`A non-Error object was thrown${suffix}`);
      }
      assertIsError(error, errorClass, messageIncludes, message);
    }
    thrown = error;
    doesThrow = true;
  }
  if (!doesThrow) throw new AssertionError(`Expected function to throw${suffix}`);
  return thrown;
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
export async function assertRejects<E extends Error = Error>(
  fn: () => PromiseLike<unknown>,
  errorClassOrMessage?: ErrorClass<E> | string,
  messageIncludesOrMessage?: string,
  message?: string,
): Promise<E | Error | unknown> {
  let errorClass: ErrorClass<E> | undefined;
  let messageIncludes: string | undefined;
  let thrown: unknown;

  if (typeof errorClassOrMessage !== "string") {
    if (
      errorClassOrMessage === undefined ||
      errorClassOrMessage.prototype instanceof Error ||
      errorClassOrMessage.prototype === Error.prototype
    ) {
      errorClass = errorClassOrMessage;
      messageIncludes = messageIncludesOrMessage;
    }
  } else {
    message = errorClassOrMessage;
  }
  let doesThrow = false;
  let isPromiseReturned = false;
  const suffix = message ? `: ${message}` : ".";
  try {
    const possiblePromise = fn();
    if (possiblePromise !== null && typeof possiblePromise === "object" && typeof possiblePromise.then === "function") {
      isPromiseReturned = true;
      await possiblePromise;
    } else {
      throw new Error();
    }
  } catch (error) {
    if (!isPromiseReturned) {
      throw new AssertionError(`Function throws when expected to reject${suffix}`);
    }
    if (errorClass) {
      if (!(error instanceof Error)) {
        throw new AssertionError(`A non-Error object was rejected${suffix}`);
      }
      assertIsError(error, errorClass, messageIncludes, message);
    }
    thrown = error;
    doesThrow = true;
  }
  if (!doesThrow) throw new AssertionError(`Expected function to reject${suffix}`);
  return thrown;
}

/** Throw an `AssertionError` at once. */
export function fail(message?: string): never {
  const suffix = message ? `: ${message}` : ".";
  throw new AssertionError(`Failed assertion${suffix}`);
}

/** Throw an `AssertionError` for code that must not run. */
export function unreachable(message?: string): never {
  const suffix = message ? `: ${message}` : ".";
  throw new AssertionError(`Unreachable${suffix}`);
}
