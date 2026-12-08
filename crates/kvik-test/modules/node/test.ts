/**
 * The code of `node:test`: `test` and `it`, `describe` and `suite`, their forms `skip`, `todo`, and `only`, and the
 * hooks, as `lib/test.js` of Node 26 exports them. The default export is `test`, with the others as its properties.
 * There is no `mock`, `snapshot`, or `run` yet. Its declaration is `types/test.d.ts`.
 */

import { hook, register, Suite, Test, type TestFn, type TestOptions } from "kvik:internal/test/harness";

/** A function that registers a test or a suite, with its forms. */
type Register = ((...args: unknown[]) => Promise<void>) & {
  skip: (...args: unknown[]) => Promise<void>;
  todo: (...args: unknown[]) => Promise<void>;
  only: (...args: unknown[]) => Promise<void>;
};

/** The function of `type` that registers it, and its forms, each with the options that the form sets. */
function registerOf(type: typeof Test, label: string): Register {
  const form = (overrides: TestOptions, name: string): ((...args: unknown[]) => Promise<void>) => {
    const call = (...args: unknown[]): Promise<void> => register(type, null, args, call, overrides);
    Object.defineProperty(call, "name", { value: name });
    return call;
  };
  return Object.assign(form({}, label), {
    skip: form({ skip: true }, "skip"),
    todo: form({ todo: true }, "todo"),
    only: form({ only: true }, "only"),
  });
}

export const test: Register = registerOf(Test, "test");
export const it: Register = registerOf(Test, "it");
export const describe: Register = registerOf(Suite, "describe");
export const suite: Register = registerOf(Suite, "suite");

/** Run `fn` once, before the tests of the current suite or test, or of the file. */
export function before(fn: TestFn): void {
  hook("before", fn, before);
}

/** Run `fn` once, after the tests of the current suite or test, or of the file. */
export function after(fn: TestFn): void {
  hook("after", fn, after);
}

/** Run `fn` before each test of the current suite or test, or of the file. */
export function beforeEach(fn: TestFn): void {
  hook("beforeEach", fn, beforeEach);
}

/** Run `fn` after each test of the current suite or test, or of the file. */
export function afterEach(fn: TestFn): void {
  hook("afterEach", fn, afterEach);
}

export default Object.assign(test, { after, afterEach, before, beforeEach, describe, it, suite, test });
