/**
 * The tests of one test file. `test` of `kvik:test` adds each test here, and the runner of `kvik test` plans them and
 * runs them one by one, as the runner of `deno test` does. It sees each step of a test through the functions of `bind`.
 */

import { inspect } from "kvik:internal/web/inspect";
import type { TestContext, TestDefinition, TestStepDefinition } from "kvik:test";

/**
 * The failure of a thrown value: an `Error` as it is, and another value as the text of `inspect`, as Deno reports it.
 *
 * @param error The thrown value.
 * @returns The failure.
 */
function failureOf(error: unknown): Failure {
  return { error: error instanceof Error ? error : inspect(error) };
}

/** A function of a test or a step. */
type Body = (t: TestContext) => void | Promise<void>;

/** A function of a hook. */
export type Hook = () => void | Promise<void>;

/** A registered test, with its index and the place of its registration. */
interface Entry extends TestDefinition {
  readonly index: number;
  readonly location: string;
}

/** The throw of a test, a step, or a hook. `error` is the thrown value, and it can be `undefined`. */
interface Failure {
  readonly error: unknown;
}

/** How the run of a test or a hook ended: its failure, and the count of its failed steps. */
export interface Outcome {
  readonly failure: Failure | undefined;
  readonly failedSteps: number;
}

/** The tests that the filter and `only` leave. */
export interface Plan {
  /** The count of the registered tests. */
  readonly total: number;
  /** Whether a test has `only`. */
  readonly usedOnly: boolean;
  readonly tests: readonly Entry[];
}

/** What the runner gave: the origin of the file, and the functions that tell the start and the end of a step. */
interface Host {
  readonly origin: string;
  readonly started: (name: string, location: string) => void;
  readonly finished: (
    result: "ok" | "failed" | "ignored",
    milliseconds: number,
    failedSteps: number,
    failure: Failure | undefined,
  ) => void;
}

const entries: Entry[] = [];
const hooks = { beforeAll: [] as Hook[], beforeEach: [] as Hook[], afterEach: [] as Hook[], afterAll: [] as Hook[] };
let host: Host = { origin: "", started: () => {}, finished: () => {} };

/**
 * The place of the caller of `test` or `step`: the first frame of the stack in a file, as `path:line:column`.
 *
 * @returns The place, or `unknown` when the stack names no file.
 */
function callerLocation(): string {
  for (const line of (new Error().stack ?? "").split("\n")) {
    const match = /\((\/[^)]+:\d+:\d+)\)$/.exec(line) ?? /at (\/\S+:\d+:\d+)$/.exec(line);
    if (match?.[1] !== undefined) return match[1];
  }
  return "unknown";
}

/**
 * The step of the arguments of `step`, as `t.step` of Deno reads them.
 *
 * @param first A definition, a name, or a function.
 * @param second The function, after a name.
 * @returns The definition.
 */
function stepOf(first: TestStepDefinition | string | Body, second: Body | undefined): TestStepDefinition {
  if (typeof first === "string") {
    if (typeof second !== "function") throw new TypeError("Expected function for second argument");
    return { name: first, fn: second };
  }
  if (typeof first !== "function") return first;
  if (first.name === "") throw new TypeError("The step function must have a name");
  return { name: first.name, fn: first };
}

/** The context of a test or a step. */
class Context implements TestContext {
  readonly name: string;
  readonly origin = host.origin;
  readonly parent?: Context;
  /** The count of the steps of this context that failed. */
  failedSteps = 0;

  constructor(name: string, parent?: Context) {
    this.name = name;
    if (parent !== undefined) this.parent = parent;
  }

  async step(first: TestStepDefinition | string | Body, second?: Body): Promise<boolean> {
    const definition = stepOf(first, second);
    host.started(definition.name, callerLocation());
    if (definition.ignore === true) {
      host.finished("ignored", 0, 0, undefined);
      return false;
    }
    const context = new Context(definition.name, this);
    const start = Date.now();
    let failure: Failure | undefined;
    try {
      await definition.fn(context);
    } catch (error) {
      failure = failureOf(error);
    }
    const failed = failure !== undefined || context.failedSteps > 0;
    host.finished(failed ? "failed" : "ok", Date.now() - start, context.failedSteps, failure);
    if (failed) this.failedSteps += 1;
    return !failed;
  }
}

/**
 * Give the runner the origin of the file and the functions that tell the steps, before the first run of a test.
 *
 * @param origin The URL of the file.
 * @param started Called when a step starts.
 * @param finished Called when a step ends.
 */
export function bind(origin: string, started: Host["started"], finished: Host["finished"]): void {
  host = { origin, started, finished };
}

/**
 * Add a test.
 *
 * @param definition The test, as `kvik:test` normalized it.
 */
export function register(definition: TestDefinition): void {
  entries.push({ ...definition, index: entries.length, location: callerLocation() });
}

/**
 * Add a hook.
 *
 * @param kind When the hook runs.
 * @param fn The hook.
 */
export function addHook(kind: keyof typeof hooks, fn: Hook): void {
  hooks[kind].push(fn);
}

/**
 * The test of `filter`, as `--filter` of Deno reads it: a text that the name contains, or a regular expression in
 * slashes. An expression that does not compile matches no name.
 *
 * @param filter The filter, or `undefined` for each name.
 * @returns Whether a name matches.
 */
function matcher(filter: string | undefined): (name: string) => boolean {
  if (filter === undefined) return () => true;
  if (!filter.startsWith("/") || !filter.endsWith("/")) return (name) => name.includes(filter);
  try {
    const expression = new RegExp(filter.replace(/^\/+|\/+$/g, ""));
    return (name) => expression.test(name);
  } catch {
    return () => false;
  }
}

/**
 * The tests to run: the tests that `filter` keeps, and then, when one of them has `only`, the tests with `only`.
 *
 * @param filter The filter of `--filter`, or `undefined` for each test.
 * @returns The plan.
 */
export function plan(filter: string | undefined): Plan {
  const matches = matcher(filter);
  const selected = entries.filter((entry) => matches(entry.name));
  const usedOnly = selected.some((entry) => entry.only === true);
  return {
    total: entries.length,
    usedOnly,
    tests: usedOnly ? selected.filter((entry) => entry.only === true) : selected,
  };
}

/**
 * Run the hooks `list` in order, until one throws.
 *
 * @param list The hooks.
 * @returns The failure of the first hook that throws, or `undefined`.
 */
async function runHooks(list: readonly Hook[]): Promise<Failure | undefined> {
  for (const hook of list) {
    try {
      await hook();
    } catch (error) {
      return failureOf(error);
    }
  }
  return undefined;
}

/**
 * Run the `beforeAll` hooks, after the plan.
 *
 * @returns The outcome of the hooks.
 */
export async function beforeAll(): Promise<Outcome> {
  return { failure: await runHooks(hooks.beforeAll), failedSteps: 0 };
}

/**
 * Run the `afterAll` hooks in reverse order, after the last test.
 *
 * @returns The outcome of the hooks.
 */
export async function afterAll(): Promise<Outcome> {
  return { failure: await runHooks(hooks.afterAll.toReversed()), failedSteps: 0 };
}

/**
 * Run the test at `index`: the `beforeEach` hooks, the test, and the `afterEach` hooks in reverse order. A `beforeEach`
 * hook that throws fails the test, and the `afterEach` hooks run still. An `afterEach` hook that throws fails a test
 * that passed. The promise never rejects for a throw of the test, so a failure is no fault of the runtime.
 *
 * @param index The index of the test.
 * @returns The outcome of the test.
 */
export async function run(index: number): Promise<Outcome> {
  const entry = entries[index];
  if (entry === undefined) throw new RangeError(`no test has the index ${index}`);
  const context = new Context(entry.name);
  const before = await runHooks(hooks.beforeEach);
  let failure = before;
  if (failure === undefined) {
    try {
      await entry.fn(context);
    } catch (error) {
      failure = failureOf(error);
    }
  }
  const after = await runHooks(hooks.afterEach.toReversed());
  if (before === undefined && failure === undefined && context.failedSteps === 0) failure = after;
  return { failure, failedSteps: context.failedSteps };
}
