/** The test runner of Node: `node:test`. `kvik test` runs its files as `node --test` does. */
declare module "node:test" {
  /** The options of a test or a suite. */
  export interface TestOptions {
    /** How many subtests run at once: a number, `true` for no limit, or `false` for one. */
    concurrency?: number | boolean;
    /** With `--test-only`, or in a file that runs alone, only the tests with `only` run. */
    only?: boolean;
    /** Skip the test, with the reason as a text. */
    skip?: boolean | string;
    /** Mark the test as to do: it runs, and a failure does not fail the run. */
    todo?: boolean | string;
    /** The milliseconds after which the test fails, with no limit by default. */
    timeout?: number;
    /** The number of assertions and subtests that the test must run. */
    plan?: number;
  }

  /** The function of a test: its context, and a callback when it takes two parameters. */
  export type TestFn = (t: TestContext, done: (result?: unknown) => void) => unknown;
  /** The function of a suite. */
  export type SuiteFn = (s: SuiteContext) => unknown;
  /** The function of a hook. */
  export type HookFn = (context: TestContext | SuiteContext, done: (result?: unknown) => void) => unknown;

  /** The context of a test. */
  export interface TestContext {
    readonly name: string;
    /** The names of the suites and tests around it and its own, joined with ` > `. */
    readonly fullName: string;
    /** The path of the file that runs. */
    readonly filePath: string | undefined;
    /** A signal that aborts when the test ends. */
    readonly signal: AbortSignal;
    /** The assertions of `node:assert`, each of which counts for `plan`. */
    readonly assert: Omit<typeof import("node:assert"), "AssertionError" | "strict">;
    /** Print `message` after the result of the test. */
    diagnostic: (message: string) => void;
    /** Mark the test as skipped. */
    skip: (message?: string) => void;
    /** Mark the test as to do. */
    todo: (message?: string) => void;
    /** Run only the subtests with `only`. */
    runOnly: (value: boolean) => void;
    /** Expect `count` assertions and subtests. */
    plan: (count: number) => void;
    /** Run a subtest. */
    test: TestForm;
    before: (fn: HookFn) => void;
    after: (fn: HookFn) => void;
    beforeEach: (fn: HookFn) => void;
    afterEach: (fn: HookFn) => void;
  }

  /** The context of a suite. */
  export interface SuiteContext {
    readonly name: string;
    readonly fullName: string;
    readonly filePath: string | undefined;
    readonly signal: AbortSignal;
  }

  /** A function that registers a test. */
  export interface TestForm {
    (name?: string, options?: TestOptions, fn?: TestFn): Promise<void>;
    (name?: string, fn?: TestFn): Promise<void>;
    (options?: TestOptions, fn?: TestFn): Promise<void>;
    (fn?: TestFn): Promise<void>;
  }

  /** `test` and `it`, with the forms `skip`, `todo`, and `only`. */
  export interface Test extends TestForm {
    skip: TestForm;
    todo: TestForm;
    only: TestForm;
  }

  /** A function that registers a suite. */
  export interface SuiteForm {
    (name?: string, options?: TestOptions, fn?: SuiteFn): Promise<void>;
    (name?: string, fn?: SuiteFn): Promise<void>;
    (options?: TestOptions, fn?: SuiteFn): Promise<void>;
    (fn?: SuiteFn): Promise<void>;
  }

  /** `describe` and `suite`, with the forms `skip`, `todo`, and `only`. */
  export interface Suite extends SuiteForm {
    skip: SuiteForm;
    todo: SuiteForm;
    only: SuiteForm;
  }

  export const test: Test;
  export const it: Test;
  export const describe: Suite;
  export const suite: Suite;
  export function before(fn: HookFn): void;
  export function after(fn: HookFn): void;
  export function beforeEach(fn: HookFn): void;
  export function afterEach(fn: HookFn): void;

  const run: Test & {
    test: Test;
    it: Test;
    describe: Suite;
    suite: Suite;
    before: typeof before;
    after: typeof after;
    beforeEach: typeof beforeEach;
    afterEach: typeof afterEach;
  };
  export default run;
}
