/** The code of the public module `kvik:test`. Its declaration is `types/test.d.ts`, and `type-tests/modules.ts` compares the two. */

import { integerOf } from "kvik:internal/numbers";
import { addHook, type Hook, register } from "kvik:internal/test/registry";
import type { Test, TestContext, TestDefinition, TestRegister } from "kvik:test";

/** A function of a test. */
type Body = (t: TestContext) => void | Promise<void>;

/**
 * The test of the arguments of one form of `test`, as `Deno.test` reads them.
 *
 * @param first A definition, a name, a function, or options.
 * @param second A function, or options.
 * @param third A function.
 * @returns The definition.
 */
function definitionOf(
  first: Partial<TestDefinition> | string | Body,
  second: Partial<TestDefinition> | Body | undefined,
  third: Body | undefined,
): TestDefinition {
  if (typeof first === "string") {
    if (typeof second === "function") return { name: first, fn: second };
    if (typeof third !== "function") throw new TypeError("Missing test function");
    return { ...second, name: first, fn: third };
  }
  if (typeof first === "function") {
    if (first.name === "") throw new TypeError("The test function must have a name");
    return { name: first.name, fn: first };
  }
  const fn = typeof second === "function" ? second : first.fn;
  if (fn === undefined) throw new TypeError("Expected 'fn' field in the first argument to be a test function");
  return { ...first, name: first.name ?? fn.name, fn };
}

/** The greatest `timeout`, in milliseconds: the runner reads it as a `u32`. */
const MAX_TIMEOUT = 2 ** 32 - 1;

/**
 * The form of `test` that sets `patch` on each test.
 *
 * @param patch The options of the form, or none.
 * @returns The function that registers a test.
 */
function registerWith(patch: Partial<TestDefinition>): TestRegister {
  return (first: Partial<TestDefinition> | string | Body, second?: Partial<TestDefinition> | Body, third?: Body) => {
    const definition = definitionOf(first, second, third);
    if (definition.name === "") throw new TypeError("The test name can't be empty");
    const registered = { ...definition, ...patch };
    if (registered.timeout !== undefined) integerOf("The test timeout", registered.timeout, 0, MAX_TIMEOUT);
    register(registered);
  };
}

export const test: Test = Object.assign(registerWith({}), {
  ignore: registerWith({ ignore: true }),
  only: registerWith({ only: true }),
  beforeAll: (fn: Hook): void => addHook("beforeAll", fn),
  beforeEach: (fn: Hook): void => addHook("beforeEach", fn),
  afterEach: (fn: Hook): void => addHook("afterEach", fn),
  afterAll: (fn: Hook): void => addHook("afterAll", fn),
});
