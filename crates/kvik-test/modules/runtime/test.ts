/** The code of the public module `kvik:test`. Its declaration is `types/test.d.ts`, and `type-tests/modules.ts` compares the two. */

import { addHook, register } from "kvik:internal/test/registry";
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
  first: TestDefinition | string | Body | Omit<TestDefinition, "fn">,
  second?: Body | Omit<TestDefinition, "fn" | "name">,
  third?: Body,
): TestDefinition {
  if (typeof first === "function") return { name: first.name, fn: first };
  if (typeof first === "string") {
    if (typeof second === "function") return { name: first, fn: second };
    return { ...second, name: first, fn: third as Body };
  }
  // The options can give the name, and else the function gives it.
  if (typeof second === "function") return { ...first, name: "name" in first ? first.name : second.name, fn: second };
  return first as TestDefinition;
}

/**
 * The form of `test` that sets `patch` on each test.
 *
 * @param patch The options of the form, or none.
 * @returns The function that registers a test.
 */
function registerWith(patch: Partial<TestDefinition>): TestRegister {
  return ((first: never, second?: never, third?: never) => {
    const definition = definitionOf(first, second, third);
    if (definition.name === "") throw new TypeError("The test function must have a name");
    register({ ...definition, ...patch });
  }) as TestRegister;
}

export const test: Test = Object.assign(registerWith({}), {
  ignore: registerWith({ ignore: true }),
  only: registerWith({ only: true }),
  beforeAll: (fn: () => void | Promise<void>): void => addHook("beforeAll", fn),
  beforeEach: (fn: () => void | Promise<void>): void => addHook("beforeEach", fn),
  afterEach: (fn: () => void | Promise<void>): void => addHook("afterEach", fn),
  afterAll: (fn: () => void | Promise<void>): void => addHook("afterAll", fn),
});
