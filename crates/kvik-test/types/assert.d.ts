/** The assertions of `@std/assert` 1.0.19, with the same names and messages, as std writes them without colors. */
declare module "kvik:assert" {
  /** The error of a failed assertion. */
  export class AssertionError extends Error {
    constructor(message: string, options?: ErrorOptions);
  }

  /** `true` when `a` and `b` are deeply equal. A `WeakMap` or a `WeakSet` throws a `TypeError`. */
  export function equal(a: unknown, b: unknown): boolean;

  /** Throw an `AssertionError` with `message` when `expr` is falsy. */
  export function assert(expr: unknown, message?: string): asserts expr;

  /** Throw an `AssertionError` with `message` when `expr` is truthy. */
  export function assertFalse(expr: unknown, message?: string): asserts expr is false | 0 | 0n | "" | null | undefined;

  /** Throw an `AssertionError` when `actual` and `expected` are not deeply equal. */
  export function assertEquals<T>(actual: T, expected: T, message?: string): void;

  /** Throw an `AssertionError` when `actual` and `expected` are deeply equal. */
  export function assertNotEquals<T>(actual: T, expected: T, message?: string): void;

  /** Throw an `AssertionError` when `Object.is(actual, expected)` is `false`. */
  export function assertStrictEquals<T>(actual: unknown, expected: T, message?: string): asserts actual is T;

  /** Throw an `AssertionError` when `actual` is `null` or `undefined`. */
  export function assertExists<T>(actual: T, message?: string): asserts actual is NonNullable<T>;

  /** Throw an `AssertionError` when `actual` is not an instance of `expectedType`. */
  export function assertInstanceOf<T extends abstract new (...args: never[]) => unknown>(
    actual: unknown,
    expectedType: T,
    message?: string,
  ): asserts actual is InstanceType<T>;

  /** Throw an `AssertionError` when `expected` does not match `actual`. */
  export function assertMatch(actual: string, expected: RegExp, message?: string): void;

  /** Throw an `AssertionError` when `actual` does not contain `expected`. */
  export function assertStringIncludes(actual: string, expected: string, message?: string): void;

  /** Throw an `AssertionError` when `actual` lacks a value of `expected`. An object value matches by deep equality. */
  export function assertArrayIncludes<T>(
    actual: ArrayLike<T> & object,
    expected: ArrayLike<T> & object,
    message?: string,
  ): void;

  /** Run `fn` and return the error that it throws. Throw an `AssertionError` when it does not throw. */
  export function assertThrows(fn: () => unknown, message?: string): unknown;
  /** Run `fn` and return the error that it throws. Check its class and its message too. */
  export function assertThrows<E extends Error = Error>(
    fn: () => unknown,
    errorClass: abstract new (...args: never[]) => E,
    messageIncludes?: string,
    message?: string,
  ): E;

  /** Run `fn` and return the error that its promise rejects with. Throw an `AssertionError` when it does not reject. */
  export function assertRejects(fn: () => PromiseLike<unknown>, message?: string): Promise<unknown>;
  /** Run `fn` and return the error that its promise rejects with. Check its class and its message too. */
  export function assertRejects<E extends Error = Error>(
    fn: () => PromiseLike<unknown>,
    errorClass: abstract new (...args: never[]) => E,
    messageIncludes?: string,
    message?: string,
  ): Promise<E>;

  /** Throw an `AssertionError` when `error` is not an `Error`, or is not an instance of `errorClass`, or its message lacks `messageMatches`. */
  export function assertIsError<E extends Error = Error>(
    error: unknown,
    errorClass?: abstract new (...args: never[]) => E,
    messageMatches?: string | RegExp,
    message?: string,
  ): asserts error is E;

  /** Throw an `AssertionError` at once. */
  export function fail(message?: string): never;

  /** Throw an `AssertionError` for code that must not run. */
  export function unreachable(message?: string): never;
}
