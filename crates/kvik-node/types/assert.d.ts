/** The assertions of Node: `node:assert` and `node:assert/strict`. */
declare module "node:assert" {
  /** The options of an `AssertionError`. */
  export interface AssertionErrorOptions {
    message?: string | Error;
    actual?: unknown;
    expected?: unknown;
    operator?: string;
    stackStartFn?: (...args: never[]) => unknown;
    diff?: "simple" | "full";
  }

  /** The error of a failed assertion. */
  export class AssertionError extends Error {
    constructor(options: AssertionErrorOptions);
    generatedMessage: boolean;
    code: "ERR_ASSERTION";
    actual: unknown;
    expected: unknown;
    operator: string | undefined;
    diff: "simple" | "full";
    /** `AssertionError [ERR_ASSERTION]: ` and the message. */
    toString(): string;
  }

  /** A message: a text with `util.format` arguments, an error to throw instead, or a function of the two values. */
  type Message = [message?: string | Error | ((actual: unknown, expected: unknown) => string), ...args: unknown[]];
  /** What a thrown error must match: a class, a pattern, a validation function, or an object of its properties. */
  type Expected = RegExp | ((...args: never[]) => unknown) | object;

  export function ok(value: unknown, ...message: Message): asserts value;
  export function fail(message?: string | Error): never;
  export function equal(actual: unknown, expected: unknown, ...message: Message): void;
  export function notEqual(actual: unknown, expected: unknown, ...message: Message): void;
  export function deepEqual(actual: unknown, expected: unknown, ...message: Message): void;
  export function notDeepEqual(actual: unknown, expected: unknown, ...message: Message): void;
  export function strictEqual<T>(actual: unknown, expected: T, ...message: Message): asserts actual is T;
  export function notStrictEqual(actual: unknown, expected: unknown, ...message: Message): void;
  export function deepStrictEqual<T>(actual: unknown, expected: T, ...message: Message): asserts actual is T;
  export function notDeepStrictEqual(actual: unknown, expected: unknown, ...message: Message): void;
  export function match(value: string, pattern: RegExp, ...message: Message): void;
  export function doesNotMatch(value: string, pattern: RegExp, ...message: Message): void;
  export function throws(fn: () => unknown, error?: Expected | string, message?: string): void;
  export function doesNotThrow(fn: () => unknown, error?: Expected | string, message?: string): void;
  export function rejects(
    promise: Promise<unknown> | (() => Promise<unknown>),
    error?: Expected | string,
    message?: string,
  ): Promise<void>;
  export function doesNotReject(
    promise: Promise<unknown> | (() => Promise<unknown>),
    error?: Expected | string,
    message?: string,
  ): Promise<void>;
  export function ifError(value: unknown): asserts value is null | undefined;

  /** The assertions, callable as `ok`. */
  export interface Assert {
    (value: unknown, ...message: Message): asserts value;
    AssertionError: typeof AssertionError;
    ok: typeof ok;
    fail: typeof fail;
    equal: typeof equal;
    notEqual: typeof notEqual;
    deepEqual: typeof deepEqual;
    notDeepEqual: typeof notDeepEqual;
    strictEqual: typeof strictEqual;
    notStrictEqual: typeof notStrictEqual;
    deepStrictEqual: typeof deepStrictEqual;
    notDeepStrictEqual: typeof notDeepStrictEqual;
    match: typeof match;
    doesNotMatch: typeof doesNotMatch;
    throws: typeof throws;
    doesNotThrow: typeof doesNotThrow;
    rejects: typeof rejects;
    doesNotReject: typeof doesNotReject;
    ifError: typeof ifError;
    /** The assertions with the strict comparisons under the loose names too. */
    strict: Assert;
  }

  export const strict: Assert;
  const assert: Assert;
  export default assert;
}

declare module "node:assert/strict" {
  import type { Assert } from "node:assert";

  export {
    AssertionError,
    deepStrictEqual,
    deepStrictEqual as deepEqual,
    doesNotMatch,
    doesNotReject,
    doesNotThrow,
    fail,
    ifError,
    match,
    notDeepStrictEqual,
    notDeepStrictEqual as notDeepEqual,
    notStrictEqual,
    notStrictEqual as notEqual,
    ok,
    rejects,
    strict,
    strictEqual,
    strictEqual as equal,
    throws,
  } from "node:assert";

  const strict: Assert;
  export default strict;
}
