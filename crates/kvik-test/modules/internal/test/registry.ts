/**
 * The tests of one test file. `test` of `kvik:test` adds each test here, and the runner of `kvik test` lists them and
 * runs them one by one, as the runner of `deno test` does.
 */

import type { TestContext, TestDefinition, TestStepDefinition } from "kvik:test";

/** A function of a test, a step, or a hook. */
type Body = (t: TestContext) => void | Promise<void>;

/** A registered test, with the place of its registration. */
interface Entry {
  readonly name: string;
  readonly fn: Body;
  readonly ignore: boolean;
  readonly only: boolean;
  readonly timeout: number;
  readonly location: string | undefined;
}

/** What the runner needs to know of a test before its run. */
export interface Description {
  readonly index: number;
  readonly name: string;
  readonly ignore: boolean;
  readonly only: boolean;
  readonly timeout: number;
  readonly location: string | undefined;
}

/** The result of a step, in the order of its start. A step of a step follows it, with a greater depth. */
export interface StepOutcome {
  readonly depth: number;
  readonly name: string;
  result: "ok" | "failed" | "ignored";
  milliseconds: number;
  error: unknown;
  readonly location: string | undefined;
}

/** The result of a test: its failure, or `undefined`, and its steps. */
export interface Outcome {
  readonly failed: { readonly error: unknown } | undefined;
  readonly failedSteps: number;
  readonly steps: StepOutcome[];
}

const entries: Entry[] = [];
const hooks = {
  beforeAll: [] as (() => void | Promise<void>)[],
  beforeEach: [] as (() => void | Promise<void>)[],
  afterEach: [] as (() => void | Promise<void>)[],
  afterAll: [] as (() => void | Promise<void>)[],
};
/** The run of the `beforeAll` hooks, which the first test starts. */
let started: Promise<{ readonly error: unknown } | undefined> | undefined;

/**
 * The place of the caller of `test`: the first frame of the stack in a file, as `path:line:column`.
 *
 * @returns The place, or `undefined` when the stack names no file.
 */
function callerLocation(): string | undefined {
  const stack = new Error().stack ?? "";
  for (const line of stack.split("\n")) {
    const match = /\((\/[^)]+:\d+:\d+)\)$/.exec(line) ?? /at (\/\S+:\d+:\d+)$/.exec(line);
    if (match !== null) return match[1];
  }
  return undefined;
}

/**
 * Add a test.
 *
 * @param definition The test, as `kvik:test` normalized it.
 */
export function register(definition: TestDefinition): void {
  entries.push({
    name: definition.name,
    fn: definition.fn,
    ignore: definition.ignore ?? false,
    only: definition.only ?? false,
    timeout: definition.timeout ?? 0,
    location: callerLocation(),
  });
}

/**
 * Add a hook.
 *
 * @param kind When the hook runs.
 * @param fn The hook.
 */
export function addHook(kind: keyof typeof hooks, fn: () => void | Promise<void>): void {
  hooks[kind].push(fn);
}

/**
 * The tests whose name matches `filter`: a text that the name contains, or a regular expression in slashes.
 *
 * @param filter The filter of `--filter`, or `undefined` for each test.
 * @returns The description of each test that matches.
 */
export function descriptions(filter: string | undefined): Description[] {
  let matches = (_name: string): boolean => true;
  if (filter !== undefined) {
    const pattern = /^\/(.*)\/$/.exec(filter);
    if (pattern?.[1] !== undefined) {
      const expression = new RegExp(pattern[1]);
      matches = (name) => expression.test(name);
    } else {
      matches = (name) => name.includes(filter);
    }
  }
  return entries.flatMap((entry, index): Description[] =>
    matches(entry.name)
      ? [
          {
            index,
            name: entry.name,
            ignore: entry.ignore,
            only: entry.only,
            timeout: entry.timeout,
            location: entry.location,
          },
        ]
      : [],
  );
}

/**
 * Run the hooks `list`, and give the error of the first one that throws.
 *
 * @param list The hooks, in their order.
 * @returns The error, or `undefined`.
 */
async function runHooks(
  list: readonly (() => void | Promise<void>)[],
): Promise<{ readonly error: unknown } | undefined> {
  for (const hook of list) {
    try {
      await hook();
    } catch (error) {
      return { error };
    }
  }
  return undefined;
}

/** The steps of the running test, and the count of the failed steps at its top. */
interface StepRecord {
  readonly steps: StepOutcome[];
  failedSteps: number;
}

/**
 * The context of a test or a step.
 *
 * @param name The name of the test or the step.
 * @param origin The URL of the file.
 * @param parent The context of the parent, or `undefined` for a test.
 * @param depth The depth of the steps of this context.
 * @param record Where the steps go.
 * @returns The context.
 */
function context(
  name: string,
  origin: string,
  parent: TestContext | undefined,
  depth: number,
  record: StepRecord,
): TestContext {
  const self: TestContext = {
    name,
    origin,
    ...(parent === undefined ? {} : { parent }),
    async step(first: TestStepDefinition | string | Body, second?: Body): Promise<boolean> {
      const definition: TestStepDefinition =
        typeof first === "string"
          ? { name: first, fn: second as Body }
          : typeof first === "function"
            ? { name: first.name, fn: first }
            : first;
      const step: StepOutcome = {
        depth,
        name: definition.name,
        result: "ignored",
        milliseconds: 0,
        error: undefined,
        location: callerLocation(),
      };
      record.steps.push(step);
      if (definition.ignore === true) return false;
      const start = Date.now();
      const before = record.steps.length;
      try {
        await definition.fn(context(definition.name, origin, self, depth + 1, record));
        step.result = "ok";
      } catch (error) {
        step.result = "failed";
        step.error = error;
      }
      // A failed step of this step fails this step too.
      if (record.steps.slice(before).some((child) => child.depth === depth + 1 && child.result === "failed")) {
        step.result = "failed";
      }
      step.milliseconds = Date.now() - start;
      if (step.result === "failed" && depth === 1) record.failedSteps += 1;
      return step.result === "ok";
    },
  } as TestContext;
  return self;
}

/**
 * Run the test at `index`: the `beforeAll` hooks before the first test, the `beforeEach` hooks, the test, and the
 * `afterEach` hooks in reverse order. The promise never rejects, so a failure is no fault of the runtime.
 *
 * @param index The index of the test.
 * @param origin The URL of the file.
 * @returns The outcome of the test.
 */
export async function run(index: number, origin: string): Promise<Outcome> {
  const entry = entries[index];
  const record: StepRecord = { steps: [], failedSteps: 0 };
  if (entry === undefined) {
    return { failed: { error: new Error(`no test has the index ${index}`) }, failedSteps: 0, steps: [] };
  }
  started ??= runHooks(hooks.beforeAll);
  let failed = (await started) ?? (await runHooks(hooks.beforeEach));
  if (failed === undefined) {
    try {
      await entry.fn(context(entry.name, origin, undefined, 1, record));
    } catch (error) {
      failed = { error };
    }
  }
  const after = await runHooks(hooks.afterEach.toReversed());
  failed ??= after;
  return { failed, failedSteps: record.failedSteps, steps: record.steps };
}

/**
 * Run the `afterAll` hooks in reverse order, after the last test.
 *
 * @returns The error of the first hook that throws, or `undefined`.
 */
export async function finish(): Promise<{ readonly error: unknown } | undefined> {
  return started === undefined ? undefined : await runHooks(hooks.afterAll.toReversed());
}
