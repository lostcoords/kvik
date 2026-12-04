/**
 * The tests of a test file, as `Deno.test` registers them. `kvik test` imports each test file, and then runs its tests
 * in the order of their registration. Each file has its own runtime, so the tests of one file share their state, as in
 * Deno. The permissions, the sanitizers, `retry`, `repeats`, and `each` of Deno are missing.
 */
declare module "kvik:test" {
  /** The context of a running test or step. */
  export interface TestContext {
    /** The name of the test or the step. */
    name: string;
    /** The `file:` URL of the test file. */
    origin: string;
    /** The context of the test or the step that runs this step. */
    parent?: TestContext;
    /** Run a step of this test, and give whether it passed. A failed step fails its test. */
    step: {
      (definition: TestStepDefinition): Promise<boolean>;
      (name: string, fn: (t: TestContext) => void | Promise<void>): Promise<boolean>;
      (fn: (t: TestContext) => void | Promise<void>): Promise<boolean>;
    };
  }

  /** A step of a test. */
  export interface TestStepDefinition {
    fn: (t: TestContext) => void | Promise<void>;
    name: string;
    /** Skip the step. */
    ignore?: boolean;
  }

  /** A test. */
  export interface TestDefinition {
    fn: (t: TestContext) => void | Promise<void>;
    name: string;
    /** Skip the test. */
    ignore?: boolean;
    /** Run only the tests with `only`. A run with such a test fails, because `only` is for a debug session. */
    only?: boolean;
    /**
     * The most milliseconds of the test, an integer from 0 to 4294967295. The runner stops a longer test, also a busy
     * loop. `0` sets no limit. Another value throws at the registration: a `TypeError` for a value that is no number,
     * and a `RangeError` for NaN, a fraction, or a number out of range.
     */
    timeout?: number;
  }

  /** The forms of a registration of a test. */
  export interface TestRegister {
    (t: TestDefinition): void;
    (name: string, fn: (t: TestContext) => void | Promise<void>): void;
    (fn: (t: TestContext) => void | Promise<void>): void;
    (name: string, options: Omit<TestDefinition, "fn" | "name">, fn: (t: TestContext) => void | Promise<void>): void;
    (options: Omit<TestDefinition, "fn" | "name">, fn: (t: TestContext) => void | Promise<void>): void;
    (options: Omit<TestDefinition, "fn">, fn: (t: TestContext) => void | Promise<void>): void;
  }

  /** `test`, its shortcuts, and its hooks. */
  export interface Test extends TestRegister {
    /** Register a test with `ignore`. */
    ignore: TestRegister;
    /** Register a test with `only`. */
    only: TestRegister;
    /** Run `fn` once before the first test of the file. A throw fails the file, and no test of it runs. */
    beforeAll: (fn: () => void | Promise<void>) => void;
    /** Run `fn` before each test. A throw fails the test. */
    beforeEach: (fn: () => void | Promise<void>) => void;
    /** Run `fn` after each test, in the reverse order of the registration. A throw fails a test that passed. */
    afterEach: (fn: () => void | Promise<void>) => void;
    /** Run `fn` once after the last test of the file, in the reverse order of the registration. A throw fails the file. */
    afterAll: (fn: () => void | Promise<void>) => void;
  }

  /** Register a test, as `Deno.test` does. A function without a name needs a named function. */
  export const test: Test;
}
