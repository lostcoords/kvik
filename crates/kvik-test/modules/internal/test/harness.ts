/**
 * The tests of `node:test`, as `lib/internal/test_runner/test.js` and `harness.js` of Node 26 run them: a tree of tests
 * and suites under a root, the hooks, the filters of names and of `only`, the order of the reports, and the summary at
 * `beforeExit`. A test that a running test or the body of a suite registers belongs to it; after an `await`, the engine
 * keeps no context (KVIK-44), so such a test belongs to the root.
 */

import { invalidArgType } from "kvik:internal/node/errors";
import { validateInteger, validateNumber } from "kvik:internal/node/validators";
import {
  count,
  counters,
  EVENT_MARK,
  type ReportedError,
  SpecReporter,
  type TestData,
  type TestEvent,
} from "kvik:internal/test/report";
import { inspect } from "kvik:internal/web/inspect";
import assert from "node:assert";

/** The function of a test or a hook: its context, and a callback when it takes two parameters. */
export type TestFn = (context: never, done: (error?: unknown) => void) => unknown;

/** The options of a test or a suite. */
export interface TestOptions {
  readonly concurrency?: number | boolean;
  readonly only?: boolean;
  readonly skip?: boolean | string;
  readonly todo?: boolean | string;
  readonly timeout?: number;
  readonly plan?: number;
}

/** The hooks of a test or a suite. */
type HookName = "before" | "after" | "beforeEach" | "afterEach";

/** The error of a failed test, as `ERR_TEST_FAILURE` of Node: the cause is what failed. */
class TestFailure extends Error {
  readonly code = "ERR_TEST_FAILURE";
  readonly failureType: string;
  /** The place of the hook that failed, for a `hookFailed` failure. */
  loc: { file?: string; line?: number; column?: number } = {};

  constructor(cause: unknown, failureType: string) {
    super("test failed", { cause });
    this.failureType = failureType;
  }
}

/** The settings of the run: from `kvik test` for its child, else those of a file that runs alone. */
interface Config {
  readonly child: boolean;
  readonly namePatterns: readonly RegExp[] | null;
  readonly skipPatterns: readonly RegExp[] | null;
  /** Whether `only` filters: always in a file that runs alone, and with `--test-only` under `kvik test`. */
  readonly only: boolean;
  /** Whether `--test-only` was given, so the file runs only its tests with `only`. */
  readonly onlyFlag: boolean;
  readonly timeout: number;
}

/** The pattern of a name filter: `/source/flags`, or a text that is the source of a pattern. */
function patternOf(text: string): RegExp {
  const parts = /^\/(.*)\/([a-z]*)$/.exec(text);
  return parts === null ? new RegExp(text) : new RegExp(parts[1] as string, parts[2]);
}

/** The settings of this process. */
function configOf(): Config {
  const child = process.env.NODE_TEST_CONTEXT === "child";
  const given: { namePatterns?: string[]; skipPatterns?: string[]; only?: boolean; timeout?: number } = child
    ? JSON.parse(process.env.KVIK_TEST_OPTIONS ?? "{}")
    : {};
  return {
    child,
    namePatterns: given.namePatterns?.length ? given.namePatterns.map(patternOf) : null,
    skipPatterns: given.skipPatterns?.length ? given.skipPatterns.map(patternOf) : null,
    only: child ? given.only === true : true,
    onlyFlag: given.only === true,
    timeout: given.timeout ?? Number.POSITIVE_INFINITY,
  };
}

/** A frame of the V8 stack trace API, which QuickJS-NG gives to `Error.prepareStackTrace`. */
interface CallSite {
  getFileName: () => string | null;
  getLineNumber: () => number | null;
  getColumnNumber: () => number | null;
}

/** `Error` with the V8 stack trace API. */
const StackError = Error as unknown as {
  prepareStackTrace?: (error: Error, sites: CallSite[]) => unknown;
  captureStackTrace: (target: object, start?: (...args: never[]) => unknown) => void;
};

/** The place of the call of `start`: the first frame of the caller, without keeping the frames (KVIK-43). */
function locationOf(start: (...args: never[]) => unknown): { file?: string; line?: number; column?: number } {
  const prepare = StackError.prepareStackTrace;
  StackError.prepareStackTrace = (_error: Error, sites: CallSite[]): string => {
    const site = sites[0];
    return site === undefined ? "" : JSON.stringify([site.getFileName(), site.getLineNumber(), site.getColumnNumber()]);
  };
  const holder: { stack?: string } = {};
  StackError.captureStackTrace(holder, start);
  const text = holder.stack;
  StackError.prepareStackTrace = prepare;
  if (typeof text !== "string" || text === "") return {};
  const [file, line, column] = JSON.parse(text) as [string | null, number, number];
  if (file === null) return {};
  return { file: file.startsWith("file://") ? new URL(file).pathname : file, line, column };
}

/** A time of `process.hrtime`, in nanoseconds. */
const now = (): bigint => process.hrtime.bigint();

/** The test that runs or builds now, so a test that it registers belongs to it. */
let current: Test | null = null;

/** Call `fn` with `test` as the current test. */
function within<T>(test: Test, fn: () => T): T {
  const outer = current;
  current = test;
  try {
    return fn();
  } finally {
    current = outer;
  }
}

/**
 * Call `fn` with `args` and a callback when it takes one more parameter, and give the promise of its end, as Node does:
 * a second call of the callback throws, and a promise that `fn` returns beside the callback fails `test`.
 *
 * @param test The test or the hook of `fn`.
 * @param fn The function of a test or a hook.
 * @param args Its arguments.
 * @returns A promise that settles when `fn` ends.
 */
function callTestFn(test: Test, fn: TestFn, args: unknown[]): Promise<unknown> {
  if (fn.length !== args.length + 1) return new Promise((resolve) => resolve(Reflect.apply(fn, undefined, args)));
  const ended = Promise.withResolvers<unknown>();
  let calls = 0;
  const done = (error?: unknown): void => {
    calls++;
    if (calls === 2) throw new TestFailure("callback invoked multiple times", "multipleCallbackInvocations");
    if (error) ended.reject(error);
    else ended.resolve(undefined);
  };
  let returned: unknown;
  try {
    returned = Reflect.apply(fn, undefined, [...args, done]);
  } catch (error) {
    return Promise.reject(error);
  }
  if (returned instanceof Promise) {
    test.fail(new TestFailure("passed a callback but also returned a Promise", "callbackAndPromisePresent"));
    returned.then(undefined, ended.reject);
  }
  return ended.promise;
}

/** A promise that rejects with a timeout failure after `timeout` milliseconds, and the end of its timer. */
function stopAfter(timeout: number): { readonly promise: Promise<never>; readonly stop: () => void } {
  if (timeout === Number.POSITIVE_INFINITY) return { promise: new Promise<never>(() => {}), stop: () => {} };
  let timer: ReturnType<typeof setTimeout> | undefined;
  const promise = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(
      () => reject(new TestFailure(`test timed out after ${timeout}ms`, "testTimeoutFailure")),
      timeout,
    );
  });
  return { promise, stop: () => clearTimeout(timer) };
}

/** A hook: its function, which runs once for `before` and `after`. */
class Hook {
  readonly fn: TestFn;
  readonly once: boolean;
  /** The place of the call that added the hook. */
  loc: { file?: string; line?: number; column?: number } = {};
  #ran: Promise<void> | null = null;

  constructor(fn: TestFn, once: boolean) {
    this.fn = fn;
    this.once = once;
  }

  /** Run the hook for `test` with `context`; a hook `before` or `after` runs once, also when it throws. */
  run(test: Test, context: object): Promise<void> {
    if (this.once && this.#ran !== null) return this.#ran;
    const ran = within(test, () => callTestFn(test, this.fn, [context])).then(() => {});
    if (this.once) this.#ran = ran;
    return ran;
  }
}

/** The text of an error for the report. */
function reportedError(error: unknown): ReportedError {
  const failure = error instanceof TestFailure ? error : null;
  return {
    failureType: failure?.failureType ?? "testCodeFailure",
    inspected: inspect(failure === null ? error : failure.cause, { breakLength: Number.POSITIVE_INFINITY }),
  };
}

/** A test: its function, its subtests, its hooks, and its result. */
export class Test {
  readonly type: "test" | "suite" = "test";
  readonly name: string;
  readonly parent: Test | null;
  readonly root: Test;
  readonly nesting: number;
  readonly loc: { file?: string; line?: number; column?: number };
  readonly subtests: Test[] = [];
  readonly hooks: Record<HookName, Hook[]> = { before: [], after: [], beforeEach: [], afterEach: [] };
  readonly diagnostics: string[] = [];
  readonly abort = new AbortController();
  readonly only: boolean | undefined;
  timeout: number;
  readonly concurrency: number;
  fn: TestFn;
  skipped: boolean;
  isTodo: boolean;
  message: string | null;
  error: unknown = null;
  passed = false;
  cancelled = false;
  finished = false;
  filtered = false;
  filteredByName = false;
  hasOnlyTests = false;
  runOnlySubtests = false;
  startTime: bigint | null = null;
  endTime: bigint | null = null;
  planned: number | null = null;
  assertions = 0;
  /** The order of the report among the reports of the parent: 1 for the first subtest. */
  reportOrder = 0;
  waitingOn = 1;
  readonly ready = new Map<number, Test>();
  #ownAfterEach = 0;
  /** The subtests that run now. */
  activeSubtests = 0;
  readonly #queue: (() => void)[] = [];
  /** The end of the run of this test, from its start. */
  ended: Promise<void> | null = null;
  #reportedStart = false;
  #context: object | null = null;

  constructor(parent: Test | null, name: string | undefined, options: TestOptions, fn: TestFn | undefined) {
    validateOptions(options);
    const body = typeof fn === "function" ? fn : () => {};
    this.name = typeof name === "string" && name !== "" ? name : body.name || "<anonymous>";
    this.parent = parent;
    this.root = parent === null ? this : parent.root;
    this.nesting = parent === null || parent.parent === null ? 0 : parent.nesting + 1;
    this.loc = {};
    this.fn = options.skip ? () => {} : body;
    this.only = options.only;
    this.timeout =
      options.timeout ??
      (harness.config.timeout === Number.POSITIVE_INFINITY ? parent?.timeout : harness.config.timeout) ??
      Number.POSITIVE_INFINITY;
    this.concurrency = concurrencyOf(options.concurrency, parent);
    this.skipped = options.skip !== undefined && options.skip !== false;
    this.isTodo = (options.todo !== undefined && options.todo !== false) || parent?.isTodo === true;
    this.message =
      typeof options.skip === "string" ? options.skip : typeof options.todo === "string" ? options.todo : null;
    this.planned = options.plan ?? null;
    if (parent !== null) this.#joinParent(parent);
  }

  /** Apply the filters of names and of `only` that the parent decides. */
  #joinParent(parent: Test): void {
    const config = harness.config;
    if (config.namePatterns !== null || config.skipPatterns !== null) {
      this.filteredByName = willBeFilteredByName(this, config);
      if (!this.filteredByName) {
        for (let test: Test | null = parent; test?.filteredByName; test = test.parent) {
          test.filteredByName = false;
        }
      }
    }
    if (config.only) {
      if (this.only) {
        parent.runOnlySubtests = true;
        if (parent === this.root || parent.startTime === null) {
          for (let test: Test | null = parent; test !== null && !test.hasOnlyTests; test = test.parent) {
            test.hasOnlyTests = true;
          }
        }
      } else if (this.only === false) {
        this.fn = () => {};
      }
    } else if (this.only || parent.runOnlySubtests) {
      this.diagnostics.push("'only' and 'runOnly' require the --test-only command-line option.");
    }
  }

  /** The names of the parents and of this test, joined with ` > `. */
  get fullName(): string {
    return this.parent === null || this.parent.parent === null ? this.name : `${this.parent.fullName} > ${this.name}`;
  }

  /** The context that the function of this test gets. */
  context(): object {
    this.#context ??= new TestContext(this);
    return this.#context;
  }

  /** Add a subtest, which starts when the parent can run it. */
  add(test: Test): Test {
    test.reportOrder = this.subtests.length + 1;
    this.subtests.push(test);
    return test;
  }

  /** Add the hook `name`. */
  /**
   * Add the hook `name`, added by a call of `start`. A hook `before` that a running test adds runs at once, and its
   * failure fails the test, as in Node.
   */
  addHook(name: HookName, fn: TestFn, start: (...args: never[]) => unknown): void {
    const hook = new Hook(fn, name === "before" || name === "after");
    hook.loc = locationOf(start);
    if (name === "afterEach") this.hooks.afterEach.splice(this.#ownAfterEach++, 0, hook);
    else this.hooks[name].push(hook);
    if (name === "before" && this.startTime !== null && this.parent !== null) {
      hook.run(this, this.context()).catch((error: unknown) => this.fail(new TestFailure(error, "hookFailed")));
    }
  }

  /** Start this test when its parent has room, and give the promise of its end. */
  start(): Promise<void> {
    const parent = this.parent as Test;
    this.#applyFilters();
    this.ended = new Promise<void>((resolve) => {
      const run = (): void => {
        parent.activeSubtests++;
        const ended = this.filtered ? this.#filteredRun() : this.run();
        void ended.then(() => {
          parent.activeSubtests--;
          parent.#queue.shift()?.();
          resolve();
        });
      };
      if (parent.activeSubtests < parent.concurrency) run();
      else parent.#queue.push(run);
    });
    return this.ended;
  }

  /** Leave this test out when a filter of names or of `only` asks for it. */
  #applyFilters(): void {
    if (this.error !== null) return;
    if (this.filteredByName) {
      this.filtered = true;
      return;
    }
    const parent = this.parent as Test;
    if (harness.config.only && !this.only && !this.hasOnlyTests) {
      if (parent.runOnlySubtests || parent.hasOnlyTests || this.only === false) this.filtered = true;
    }
  }

  /** End a test that a filter left out: it passes, runs nothing, and reports nothing. */
  async #filteredRun(): Promise<void> {
    this.passed = true;
    this.subtests.length = 0;
    this.postRun();
  }

  /** Run the hooks `name` of this test with `context`. A failure becomes a `hookFailed` failure. */
  async runHook(name: HookName, context: object): Promise<void> {
    for (const hook of this.hooks[name]) {
      try {
        await hook.run(this, context);
      } catch (error) {
        const failure = new TestFailure(error instanceof TestFailure ? error.cause : error, "hookFailed");
        failure.loc = hook.loc;
        throw failure;
      }
    }
  }

  /** Take the hooks `beforeEach` and `afterEach` of the parent. */
  protected inheritHooks(): void {
    const parent = this.parent as Test;
    this.hooks.beforeEach.unshift(...parent.hooks.beforeEach);
    this.hooks.afterEach.push(...parent.hooks.afterEach);
  }

  /** Run the hooks of the parent, the function, the subtests, and the own hooks `after`, then end. */
  async run(): Promise<void> {
    const parent = this.parent as Test;
    this.inheritHooks();
    this.startTime = now();
    const context = this.context();
    const skippedBefore = this.skipped;
    let afterEachRan = false;
    const afterEach = async (): Promise<void> => {
      if (afterEachRan || skippedBefore || parent.hooks.afterEach.length === 0) return;
      afterEachRan = true;
      await parent.runHook("afterEach", context);
    };
    harness.running.add(this);
    harness.started = true;
    const stop = stopAfter(this.timeout);
    try {
      if (parent.hooks.before.length > 0) await parent.runHook("before", parent.context());
      if (parent.hooks.beforeEach.length > 0 && !this.skipped) await parent.runHook("beforeEach", context);
      await Promise.race([within(this, () => callTestFn(this, this.fn, [context])), stop.promise]);
      await Promise.race([this.#subtestsDone(), stop.promise]);
      this.#checkPlan();
      this.pass();
      await afterEach();
      await this.runHook("after", context);
    } catch (error) {
      if (error instanceof TestFailure && error.failureType === "testTimeoutFailure") this.cancel(error);
      else this.fail(error instanceof TestFailure ? error : new TestFailure(error, "testCodeFailure"));
      await afterEach().catch(() => {});
      await this.runHook("after", context).catch(() => {});
    } finally {
      stop.stop();
      harness.running.delete(this);
      this.abort.abort();
    }
    this.postRun();
  }

  /** The end of each subtest that started, also of those that start meanwhile. */
  async #subtestsDone(): Promise<void> {
    for (let waited = 0; waited < this.subtests.length; ) {
      const pending = this.subtests.map((test) => test.ended ?? Promise.resolve());
      waited = pending.length;
      await Promise.all(pending);
    }
  }

  /** Fail when `plan` expected another number of assertions and subtests. */
  #checkPlan(): void {
    if (this.planned !== null && this.planned !== this.assertions) {
      throw new TestFailure(
        `plan expected ${this.planned} assertions but received ${this.assertions}`,
        "testCodeFailure",
      );
    }
  }

  /** Fail with `error`, unless the test failed already. */
  fail(error: unknown): void {
    if (this.error !== null) return;
    this.passed = false;
    this.error = error;
  }

  /** Pass, unless the test failed. */
  pass(): void {
    if (this.error !== null) return;
    this.passed = true;
  }

  /** Cancel a test that has not ended: it fails, and its signal aborts. */
  cancel(error?: unknown): void {
    if (this.endTime !== null || this.error !== null) return;
    this.fail(error ?? new TestFailure("test did not finish before its parent and was cancelled", "cancelledByParent"));
    this.cancelled = true;
    this.abort.abort();
  }

  /** End this test: fail it for its failed subtests, and give it to its parent to report in order. */
  postRun(pending?: unknown): void {
    this.endTime ??= now();
    this.startTime ??= this.endTime;
    let failed = 0;
    for (const subtest of this.subtests) {
      if (!subtest.finished && subtest.endTime === null) {
        subtest.cancel(pending);
        subtest.postRun(pending);
      }
      if (!subtest.passed && !subtest.isTodo) failed++;
    }
    if ((this.passed || this.parent === null) && failed > 0) {
      this.fail(new TestFailure(`${failed} subtest${failed > 1 ? "s" : ""} failed`, "subtestsFailed"));
    }
    if (this.parent === null) return;
    this.parent.ready.set(this.reportOrder, this);
    this.parent.processReady(false);
  }

  /** Report the subtests that are ready, in order, while the reports above them have gone out. */
  processReady(canSend: boolean): void {
    let send = canSend;
    while (this.ready.has(this.waitingOn)) {
      send ||= this.isClearToSend();
      if (!send) return;
      const subtest = this.ready.get(this.waitingOn) as Test;
      if (this.waitingOn === 1 && this.parent !== null && !subtest.filtered) this.reportStarted();
      this.ready.delete(this.waitingOn);
      subtest.finalize();
    }
  }

  /** Whether the reports before this one, and those of each parent, have gone out. */
  isClearToSend(): boolean {
    return this.parent === null || (this.parent.waitingOn === this.reportOrder && this.parent.isClearToSend());
  }

  /** Report the ready subtests and this test, and let the next sibling report. */
  finalize(): void {
    this.processReady(true);
    if (!this.filtered) this.report();
    (this.parent as Test).waitingOn++;
    this.finished = true;
    if (this.parent === this.root) harness.topLevelEnded();
  }

  /** Send the start of this test and of each parent that has not sent one. */
  reportStarted(): void {
    if (this.#reportedStart || this.parent === null) return;
    this.#reportedStart = true;
    this.parent.reportStarted();
    harness.emit({ type: "test:start", data: { name: this.name, nesting: this.nesting } });
  }

  /** Send the start when no subtest sent it, the end, and the diagnostics. */
  report(): void {
    if (!this.subtests.some((test) => !test.filtered)) this.reportStarted();
    const data: TestData = {
      name: this.name,
      nesting: this.nesting,
      ...this.loc,
      ...(this.skipped ? { skip: this.message ?? true } : this.isTodo ? { todo: this.message ?? true } : {}),
      details: {
        duration_ms: Number((this.endTime as bigint) - (this.startTime as bigint)) / 1_000_000,
        type: this.type,
        cancelled: this.cancelled,
        ...(this.passed ? {} : { error: reportedError(this.error) }),
      },
    };
    harness.emit({ type: this.passed ? "test:pass" : "test:fail", data });
    for (const message of this.diagnostics) {
      harness.emit({ type: "test:diagnostic", data: { nesting: this.nesting, message } });
    }
  }
}

/** The greatest delay of a timer, which bounds `timeout`. */
const TIMEOUT_MAX = 2 ** 31 - 1;

/** Check the options of a test as the constructor of `Test` of Node does. */
function validateOptions(options: TestOptions): void {
  const concurrency: unknown = options.concurrency;
  if (typeof concurrency === "number") validateInteger(concurrency, "options.concurrency", 1, 2 ** 32 - 1);
  else if (concurrency !== undefined && concurrency !== null && typeof concurrency !== "boolean") {
    throw invalidArgType("options.concurrency", "one of type boolean or number", concurrency);
  }
  const timeout: unknown = options.timeout;
  if (timeout !== undefined && timeout !== null && timeout !== Number.POSITIVE_INFINITY) {
    validateNumber(timeout, "options.timeout", 0, TIMEOUT_MAX);
  }
}

/** The concurrency of a test of `options`: a number, `true` for no limit, else the one of the parent. */
function concurrencyOf(option: number | boolean | undefined, parent: Test | null): number {
  if (typeof option === "number") return option;
  if (option === true) return Number.POSITIVE_INFINITY;
  if (option === false) return 1;
  return parent?.concurrency ?? 1;
}

/** Whether a filter of names leaves `test` out, as `testMatchesPattern` of Node decides. */
function willBeFilteredByName(test: Test, config: Config): boolean {
  const matches = (patterns: readonly RegExp[]): boolean => {
    for (let at: Test | null = test; at !== null && at.parent !== null; at = at.parent) {
      if (patterns.some((pattern) => pattern.test(at.name))) return true;
    }
    return patterns.some((pattern) => pattern.test(test.fullName.replaceAll(" > ", " ")));
  };
  if (config.namePatterns !== null && !matches(config.namePatterns)) return true;
  return config.skipPatterns !== null && matches(config.skipPatterns);
}

/** A suite: its body registers its tests at once, and they run after the hooks `before` of the suite. */
export class Suite extends Test {
  override readonly type = "suite";
  readonly #build: Promise<void>;

  constructor(parent: Test | null, name: string | undefined, options: TestOptions, fn: TestFn | undefined) {
    super(parent, name, options, fn);
    if (options.timeout === undefined) this.timeout = Number.POSITIVE_INFINITY;
    const body = this.fn;
    this.fn = () => {};
    const fail = (error: unknown): void => this.fail(new TestFailure(error, "testCodeFailure"));
    let built: unknown;
    try {
      built = within(this, () => Reflect.apply(body, undefined, [this.context()]));
    } catch (error) {
      fail(error);
    }
    this.#build = Promise.resolve(built).then(() => {}, fail);
  }

  /** The context of the suite, which the body and the hooks get. */
  override context(): object {
    return new SuiteContext(this);
  }

  /** Run the hooks `before`, the tests of the suite, and the hooks `after`, then end. */
  override async run(): Promise<void> {
    const parent = this.parent as Test;
    this.inheritHooks();
    await this.#build;
    this.startTime = now();
    const context = this.context();
    const stop = stopAfter(this.timeout);
    try {
      if (parent.hooks.before.length > 0) await parent.runHook("before", parent.context());
      await this.runHook("before", context);
      const subtests = this.skipped || this.error !== null ? [] : this.subtests;
      await Promise.race([Promise.all(subtests.map((test) => test.start())), stop.promise]);
      await this.runHook("after", context);
      this.pass();
    } catch (error) {
      await this.runHook("after", context).catch(() => {});
      this.fail(error instanceof TestFailure ? error : new TestFailure(error, "testCodeFailure"));
    } finally {
      stop.stop();
    }
    this.postRun();
  }
}

/** The context of a test: its name, its signal, and the functions that act on it. */
export class TestContext {
  readonly #test: Test;

  constructor(test: Test) {
    this.#test = test;
  }

  /** The name of the test. */
  get name(): string {
    return this.#test.name;
  }

  /** The names of the parents and of the test, joined with ` > `. */
  get fullName(): string {
    return this.#test.fullName;
  }

  /** The path of the file that runs. */
  get filePath(): string | undefined {
    return harness.entryFile;
  }

  /** A signal that aborts when the test ends. */
  get signal(): AbortSignal {
    return this.#test.abort.signal;
  }

  /** Print `message` after the result of the test. */
  diagnostic(message: string): void {
    this.#test.diagnostics.push(message);
  }

  /** Mark the test as skipped, with `message` as the reason. */
  skip(message?: string): void {
    this.#test.skipped = true;
    this.#test.message = message ?? null;
  }

  /** Mark the test as to do, with `message` as the reason. */
  todo(message?: string): void {
    this.#test.isTodo = true;
    this.#test.message = message ?? null;
  }

  /** Run only the subtests with `only`, when `value` is true. */
  runOnly(value: boolean): void {
    this.#test.runOnlySubtests = Boolean(value);
  }

  /** Expect `count` assertions and subtests. */
  plan(count: number): void {
    if (this.#test.planned !== null && this.#test.startTime !== null && this.#test.assertions > 0) {
      throw new TestFailure("cannot set plan more than once", "testCodeFailure");
    }
    this.#test.planned = count;
  }

  /** The assertions of `node:assert`, each of which counts for `plan`. */
  get assert(): Record<string, (...args: unknown[]) => unknown> {
    const test = this.#test;
    const counted: Record<string, (...args: unknown[]) => unknown> = {};
    for (const name of ASSERTIONS) {
      const check = (assert as unknown as Record<string, (...args: unknown[]) => unknown>)[name];
      if (typeof check !== "function") continue;
      counted[name] = (...args: unknown[]) => {
        test.assertions++;
        return Reflect.apply(check, assert, args);
      };
    }
    return counted;
  }

  /** Run a subtest, and give the promise of its end. */
  test(name?: unknown, options?: unknown, fn?: unknown): Promise<void> {
    this.#test.assertions++;
    return register(Test, this.#test, [name, options, fn], this.test);
  }

  /** Run `fn` once, before the subtests. */
  before(fn: TestFn): void {
    this.#test.addHook("before", fn, this.before);
  }

  /** Run `fn` once, after the test. */
  after(fn: TestFn): void {
    this.#test.addHook("after", fn, this.after);
  }

  /** Run `fn` before each subtest. */
  beforeEach(fn: TestFn): void {
    this.#test.addHook("beforeEach", fn, this.beforeEach);
  }

  /** Run `fn` after each subtest. */
  afterEach(fn: TestFn): void {
    this.#test.addHook("afterEach", fn, this.afterEach);
  }
}

/** The assertions of `t.assert`, each of which counts for `t.plan`. */
const ASSERTIONS = [
  "deepEqual",
  "deepStrictEqual",
  "doesNotMatch",
  "doesNotReject",
  "doesNotThrow",
  "equal",
  "fail",
  "ifError",
  "match",
  "notDeepEqual",
  "notDeepStrictEqual",
  "notEqual",
  "notStrictEqual",
  "ok",
  "partialDeepStrictEqual",
  "rejects",
  "strictEqual",
  "throws",
];

/** The context of a suite: its name and its signal. */
export class SuiteContext {
  readonly #suite: Suite;

  constructor(suite: Suite) {
    this.#suite = suite;
  }

  /** The name of the suite. */
  get name(): string {
    return this.#suite.name;
  }

  /** The names of the parents and of the suite, joined with ` > `. */
  get fullName(): string {
    return this.#suite.fullName;
  }

  /** The path of the file that runs. */
  get filePath(): string | undefined {
    return harness.entryFile;
  }

  /** A signal that aborts when the suite ends. */
  get signal(): AbortSignal {
    return this.#suite.abort.signal;
  }
}

/** The state of the run in this process: the root, the settings, and the output. */
const harness = {
  config: configOf(),
  entryFile: process.argv[1],
  root: null as Test | null,
  running: new Set<Test>(),
  counts: counters(),
  success: true,
  reporter: null as SpecReporter | null,
  rootAfterRan: false,
  /** Whether a test has started: an error before it is a fault of the program, as in Node. */
  started: false,

  /** Send `event` to the reporter, or to `kvik test` on stdout; its result counts unless `counted` is false. */
  emit(event: TestEvent, counted = true): void {
    if (counted && (event.type === "test:pass" || event.type === "test:fail")) {
      if (!count(harness.counts, event.data, event.type === "test:pass")) harness.success = false;
    }
    if (harness.config.child) {
      process.stdout.write(`${EVENT_MARK}${JSON.stringify(event)}\n`);
      return;
    }
    harness.reporter ??= new SpecReporter();
    process.stdout.write(harness.reporter.event(event));
  },

  /** After the last top-level test, run the hooks `after` of the root. */
  topLevelEnded(): void {
    const root = harness.root as Test;
    if (root.subtests.every((test) => test.finished) && !harness.rootAfterRan) {
      harness.rootAfterRan = true;
      root.runHook("after", root.context()).catch((error: TestFailure) => {
        harness.success = false;
        harness.emit(
          {
            type: "test:fail",
            data: {
              name: harness.entryFile ?? "<root>",
              nesting: 0,
              ...error.loc,
              details: {
                duration_ms: Number(now() - (root.startTime as bigint)) / 1_000_000,
                type: "test",
                cancelled: false,
                error: reportedError(error),
              },
            },
          },
          false,
        );
      });
    }
  },
};

/** The root of the tests of this process, which the first registration makes. */
function rootTest(): Test {
  if (harness.root !== null) return harness.root;
  const root = new Test(null, "<root>", {}, undefined);
  root.runOnlySubtests = harness.config.onlyFlag;
  harness.root = root;
  root.startTime = now();
  process.on("uncaughtException", (error: unknown) => failRunning(error, "uncaughtException"));
  process.on("unhandledRejection", (error: unknown) => failRunning(error, "unhandledRejection"));
  process.once("beforeExit", finish);
  return root;
}

/** Fail the test that runs with an error that no code caught, or report the error when no test runs. */
function failRunning(error: unknown, kind: string): void {
  if (!harness.started) throw error;
  const test = [...harness.running].at(-1);
  if (test === undefined) {
    (harness.root as Test).diagnostics.push(
      `Error: A resource generated asynchronous activity after the test ended. This activity created the error "${String(error)}" which triggered an ${kind} event, caught by the test runner.`,
    );
    harness.success = false;
    return;
  }
  test.fail(new TestFailure(error, kind));
  test.abort.abort();
}

/** End the run when the loop has no work: cancel what still waits, then print the summary. */
function finish(): void {
  const root = harness.root as Test;
  root.postRun(
    new TestFailure("Promise resolution is still pending but the event loop has already resolved", "cancelledByParent"),
  );
  for (const message of root.diagnostics) harness.emit({ type: "test:diagnostic", data: { nesting: 0, message } });
  if (!harness.config.child) {
    harness.reporter ??= new SpecReporter();
    const duration = Number(now() - (root.startTime as bigint)) / 1_000_000;
    process.stdout.write(harness.reporter.summary(harness.counts, duration));
  }
  if (!harness.success || root.error !== null) process.exitCode = 1;
}

/** The parts of the arguments of `test`, `describe`, and `t.test`: a name, options, and a function, each optional. */
function argumentsOf(args: readonly unknown[]): [string | undefined, TestOptions, TestFn | undefined] {
  let [name, options, fn] = args;
  if (typeof name === "function") {
    fn = name;
    name = undefined;
  } else if (name !== null && typeof name === "object") {
    fn = options;
    options = name;
    name = undefined;
  } else if (typeof options === "function") {
    fn = options;
    options = undefined;
  }
  return [
    typeof name === "string" ? name : undefined,
    options !== null && typeof options === "object" ? (options as TestOptions) : {},
    typeof fn === "function" ? (fn as TestFn) : undefined,
  ];
}

/**
 * Register a test or a suite under `parent`, or under the current test, or under the root, and start it.
 *
 * @param type `Test` or `Suite`.
 * @param parent The parent, or `null` for the current test or the root.
 * @param args The name, the options, and the function, each optional.
 * @param start The function that the user called, whose caller is the place of the test.
 * @param overrides Options that the form of the call sets, such as `skip` for `test.skip`.
 * @returns The promise of the end of the test.
 */
export function register(
  type: typeof Test,
  parent: Test | null,
  args: readonly unknown[],
  start: (...args: never[]) => unknown,
  overrides: TestOptions = {},
): Promise<void> {
  const [name, options, fn] = argumentsOf(args);
  let owner = parent ?? current ?? rootTest();
  const late = owner.endTime !== null && owner.parent !== null;
  if (late) owner = owner.root;
  const test = owner.add(new type(owner, name, { ...options, ...overrides }, late ? undefined : fn));
  Object.assign(test.loc, locationOf(start));
  if (late) {
    test.fail(new TestFailure("test could not be started because its parent finished", "parentAlreadyFinished"));
  }
  if (owner instanceof Suite) return Promise.resolve();
  if (owner === owner.root) return Promise.resolve().then(() => test.start());
  return test.start();
}

/** Add the hook `name` to the current test, or to the root. */
export function hook(name: HookName, fn: TestFn, start: (...args: never[]) => unknown): void {
  (current ?? rootTest()).addHook(name, fn, start);
}
