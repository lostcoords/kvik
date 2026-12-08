/**
 * The code of `node:assert`: the assertions of Node and their `AssertionError`, with the messages and the line diffs of
 * Node 26, without colors. `node:assert/strict` is `assert.strict`.
 */

import { importSync } from "kvik:internal/native";
import { isDeepEqual, isDeepStrictEqual } from "kvik:internal/node/deep_equal";
import { coded, describe, invalidArgType, invalidArgValue } from "kvik:internal/node/errors";
import { validateFunction } from "kvik:internal/node/validators";
import { format } from "kvik:internal/web/format";
import { inspect } from "kvik:internal/web/inspect";

type Fn = (...args: never[]) => unknown;

/** The value of `actual` when the function threw nothing or the promise did not reject. */
const NO_EXCEPTION = Symbol("no exception");

const READABLE: Record<string, string> = {
  deepStrictEqual: "Expected values to be strictly deep-equal:",
  strictEqual: "Expected values to be strictly equal:",
  strictEqualObject: 'Expected "actual" to be reference-equal to "expected":',
  deepEqual: "Expected values to be loosely deep-equal:",
  notDeepStrictEqual: 'Expected "actual" not to be strictly deep-equal to:',
  notStrictEqual: 'Expected "actual" to be strictly unequal to:',
  notStrictEqualObject: 'Expected "actual" not to be reference-equal to "expected":',
  notDeepEqual: 'Expected "actual" not to be loosely deep-equal to:',
  notIdentical: "Values have same structure but are not reference-equal:",
  notDeepEqualUnequal: "Expected values not to be loosely deep-equal:",
};

/** The operators whose custom message still shows the diff of the values. */
const WITH_DIFF = new Set(["deepStrictEqual", "strictEqual"]);

/** The text of a value in a message: every level and item, keys sorted, getters read. */
function inspectValue(value: unknown): string {
  return inspect(value, {
    compact: false,
    customInspect: false,
    depth: 1000,
    maxArrayLength: Number.POSITIVE_INFINITY,
    sorted: true,
    getters: true,
  });
}

const NOP = 0;
const INSERT = 1;
const DELETE = -1;

/** The Myers diff of two lists of lines, from the last line to the first, as `myersDiff` of Node gives it. */
function myersDiff(actual: string[], expected: string[], commas: boolean): [number, string][] {
  const same = (a: string, b: string) => a === b || (commas && (`${a},` === b || a === `${b},`));
  const max = actual.length + expected.length;
  const v = new Int32Array(2 * max + 1);
  const trace: Int32Array[] = [];
  for (let level = 0; level <= max; level++) {
    trace.push(new Int32Array(v));
    for (let diagonal = -level; diagonal <= level; diagonal += 2) {
      const offset = diagonal + max;
      let x =
        diagonal === -level || (diagonal !== level && (v[offset - 1] as number) < (v[offset + 1] as number))
          ? (v[offset + 1] as number)
          : (v[offset - 1] as number) + 1;
      let y = x - diagonal;
      while (x < actual.length && y < expected.length && same(actual[x] as string, expected[y] as string)) {
        x++;
        y++;
      }
      v[offset] = x;
      if (x >= actual.length && y >= expected.length) return backtrack(trace, actual, expected, commas);
    }
  }
  return [];
}

function backtrack(trace: Int32Array[], actual: string[], expected: string[], commas: boolean): [number, string][] {
  const max = actual.length + expected.length;
  let x = actual.length;
  let y = expected.length;
  const result: [number, string][] = [];
  for (let level = trace.length - 1; level >= 0; level--) {
    const v = trace[level] as Int32Array;
    const diagonal = x - y;
    const offset = diagonal + max;
    const previous =
      diagonal === -level || (diagonal !== level && (v[offset - 1] as number) < (v[offset + 1] as number))
        ? diagonal + 1
        : diagonal - 1;
    const previousX = v[previous + max] as number;
    const previousY = previousX - previous;
    while (x > previousX && y > previousY) {
      const line = actual[x - 1] as string;
      result.push([NOP, commas && !line.endsWith(",") ? (expected[y - 1] as string) : line]);
      x--;
      y--;
    }
    if (level > 0) {
      if (x > previousX) result.push([INSERT, actual[--x] as string]);
      else result.push([DELETE, expected[--y] as string]);
    }
  }
  return result;
}

/** The lines of a diff, with runs of more than 5 equal lines collapsed to `...`, as `printMyersDiff` of Node. */
function printDiff(diff: [number, string][]): { message: string; skipped: boolean } {
  let message = "";
  let skipped = false;
  let nops = 0;
  for (let index = diff.length - 1; index >= 0; index--) {
    const [operation, value] = diff[index] as [number, string];
    const previous = index < diff.length - 1 ? (diff[index + 1] as [number, string])[0] : null;
    if (previous === NOP && operation !== previous) {
      if (nops === 6) message += `  ${(diff[index + 1] as [number, string])[1]}\n`;
      else if (nops === 7) {
        message += `  ${(diff[index + 2] as [number, string])[1]}\n  ${(diff[index + 1] as [number, string])[1]}\n`;
      } else if (nops >= 8) {
        message += `...\n  ${(diff[index + 1] as [number, string])[1]}\n`;
        skipped = true;
      }
      nops = 0;
    }
    if (operation === INSERT) message += `+ ${value}\n`;
    else if (operation === DELETE) message += `- ${value}\n`;
    else {
      if (nops < 5) message += `  ${value}\n`;
      nops++;
    }
  }
  return { message: `\n${message.trimEnd()}`, skipped };
}

/** The message of a failed `strictEqual` or `deepStrictEqual`: the header, then the values or their diff. */
function diffMessage(actual: unknown, expected: unknown, operator: string, full: boolean, custom?: string): string {
  const objects =
    (typeof actual === "object" && actual !== null && typeof expected === "object" && expected !== null) ||
    (typeof actual === "function" && typeof expected === "function");
  if (operator === "strictEqual" && objects) operator = "strictEqualObject";
  const inspectedActual = inspectValue(actual);
  const inspectedExpected = inspectValue(expected);
  const actualLines = inspectedActual.split("\n");
  const expectedLines = inspectedExpected.split("\n");
  let header = "+ actual - expected";
  let message: string;
  let skipped = false;
  const simple =
    actualLines.length === 1 &&
    expectedLines.length === 1 &&
    (typeof actual !== "object" || actual === null || typeof expected !== "object" || expected === null);
  if (simple) {
    const strings = typeof actual === "string" && typeof expected === "string";
    let length = inspectedActual.length + inspectedExpected.length;
    if (typeof actual === "string") length -= 2;
    if (typeof expected === "string") length -= 2;
    if (length <= 12 && (actual !== 0 || expected !== 0)) {
      message = `${inspectedActual} !== ${inspectedExpected}`;
      header = "";
    } else {
      message = `\n+ ${inspectedActual}\n- ${inspectedExpected}`;
      const columns = (globalThis as { process?: { stderr?: { isTTY?: boolean; columns?: number } } }).process?.stderr;
      if (
        strings &&
        inspectedActual.length + inspectedExpected.length <= (columns?.isTTY ? (columns.columns ?? 80) : 80)
      ) {
        let at = -1;
        for (let index = 0; index < inspectedActual.length; index++) {
          if (inspectedActual[index] !== inspectedExpected[index]) {
            if (index >= 3) at = index;
            break;
          }
        }
        if (at !== -1) message += `\n${" ".repeat(at + 2)}^`;
      }
    }
  } else if (inspectedActual === inspectedExpected) {
    operator = "notIdentical";
    header = "";
    skipped = actualLines.length > 50 && !full;
    message = skipped ? `${actualLines.slice(0, 50).join("\n")}\n...}` : inspectedActual;
  } else {
    ({ message, skipped } = printDiff(
      myersDiff(actualLines, expectedLines, actual != null && typeof actual === "object"),
    ));
  }
  return `${custom || READABLE[operator]}\n${header}${skipped ? "\n... Skipped lines" : ""}\n${message}\n`;
}

/** The message of a failed assertion with no message of its own, for an operator without a diff. */
function plainMessage(actual: unknown, expected: unknown, operator: string, full: boolean): string {
  if (operator === "notDeepStrictEqual" || operator === "notStrictEqual") {
    const base =
      operator === "notStrictEqual" && ((typeof actual === "object" && actual !== null) || typeof actual === "function")
        ? READABLE.notStrictEqualObject
        : READABLE[operator];
    const lines = inspectValue(actual).split("\n");
    if (lines.length > 50 && !full) lines.splice(46, Number.POSITIVE_INFINITY, "...");
    if (lines.length === 1) return `${base}${(lines[0] as string).length > 5 ? "\n\n" : " "}${lines[0]}`;
    return `${base}\n\n${lines.join("\n")}\n`;
  }
  let shown = inspectValue(actual);
  let other = inspectValue(expected);
  if (operator === "notDeepEqual" && shown === other) {
    const text = `${READABLE.notDeepEqual}\n\n${shown}`;
    return text.length > 1024 && !full ? `${text.slice(0, 1021)}...` : text;
  }
  if (shown.length > 512 && !full) shown = `${shown.slice(0, 509)}...`;
  if (other.length > 512 && !full) other = `${other.slice(0, 509)}...`;
  if (operator === "deepEqual") return `${READABLE.deepEqual}\n\n${shown}\n\nshould loosely deep-equal\n\n${other}`;
  const unequal = READABLE[`${operator}Unequal`];
  if (unequal) return `${unequal}\n\n${shown}\n\nshould not loosely deep-equal\n\n${other}`;
  return `${shown} ${operator} ${other}`;
}

/** A copy of the error `source` with no stack, so that a message shows it as `[Error: text]`, as `copyError` of Node. */
function copyError(source: Error): Error {
  const target = Object.assign(Object.create(Object.getPrototypeOf(source)) as Error, source);
  Object.defineProperty(target, "message", { value: source.message });
  if (Object.hasOwn(source, "cause")) {
    const cause = Error.isError(source.cause) ? copyError(source.cause) : source.cause;
    Object.defineProperty(target, "cause", { value: cause });
  }
  return target;
}

/** The options of an `AssertionError`. */
interface Options {
  message?: string | Error;
  actual?: unknown;
  expected?: unknown;
  operator?: string;
  stackStartFn?: Fn;
  diff?: "simple" | "full";
}

/** The error of a failed assertion, with the values, the operator, and the code `ERR_ASSERTION`. */
class AssertionError extends Error {
  generatedMessage: boolean;
  code: "ERR_ASSERTION" = "ERR_ASSERTION";
  actual: unknown;
  expected: unknown;
  operator: string | undefined;
  diff: "simple" | "full";

  constructor(options: Options) {
    if (options === null || typeof options !== "object") throw invalidArgType("options", "of type object", options);
    const { message, operator = undefined, stackStartFn, diff = "simple" } = options;
    let { actual, expected } = options;
    const custom = message == null ? undefined : String(message);
    if (custom === undefined && Error.isError(actual) && Error.isError(expected)) {
      actual = copyError(actual);
      expected = copyError(expected);
    }
    const full = diff === "full";
    let text: string;
    if (operator !== undefined && WITH_DIFF.has(operator)) text = diffMessage(actual, expected, operator, full, custom);
    else text = custom ?? plainMessage(actual, expected, operator as string, full);
    super(text);
    this.generatedMessage = custom === undefined;
    this.actual = actual;
    this.expected = expected;
    this.operator = operator;
    this.diff = diff;
    Object.defineProperty(this, "name", {
      value: "AssertionError [ERR_ASSERTION]",
      writable: true,
      configurable: true,
    });
    Error.captureStackTrace(this, stackStartFn);
    this.name = "AssertionError";
  }

  override toString(): string {
    return `${this.name} [${this.code}]: ${this.message}`;
  }
}

/** A failed assertion: the message is the custom one of the user, formatted or computed, else the generated one. */
interface Failure {
  actual: unknown;
  expected: unknown;
  operator: string;
  message: unknown[];
  stackStartFn: Fn;
  generatedMessage?: boolean;
}

function throwFailure(failure: Failure): never {
  const [first, ...rest] = failure.message;
  let message: string | undefined;
  if (failure.message.length === 0) message = undefined;
  else if (typeof first === "string") message = rest.length > 0 ? format(first, ...rest) : first;
  else if (Error.isError(first)) {
    if (rest.length > 0) {
      throw ambiguous(
        "message",
        `The error message was passed as error object "${Error.prototype.toString.call(first)}" has trailing arguments that would be ignored.`,
      );
    }
    throw first;
  } else if (typeof first === "function") {
    if (rest.length > 0) {
      throw ambiguous(
        "message",
        `The error message with function "${first.name || "anonymous"}" has trailing arguments that would be ignored.`,
      );
    }
    try {
      const made = first(failure.actual, failure.expected);
      message = typeof made === "string" ? made : undefined;
    } catch {
      message = undefined;
    }
  } else {
    throw invalidArgType("message", "one of type string or function", first);
  }
  const error = new AssertionError({ ...failure, message });
  if (failure.generatedMessage !== undefined) error.generatedMessage = failure.generatedMessage;
  throw error;
}

function ambiguous(name: string, reason: string): TypeError {
  return coded(TypeError, "ERR_AMBIGUOUS_ARGUMENT", `The "${name}" argument is ambiguous. ${reason}`);
}

function missingArgs(): TypeError {
  return coded(TypeError, "ERR_MISSING_ARGS", 'The "actual" and "expected" arguments must be specified');
}

/**
 * The source of the call of `fn` that failed, such as `assert(value > 0)`, read from its file as Node reads it. A
 * call that the file does not show at the position of the frame has none.
 */
function sourceOf(fn: Fn): string | undefined {
  const holder: { stack?: string } = {};
  const limit = Error.stackTraceLimit;
  Error.stackTraceLimit = 1;
  Error.captureStackTrace(holder, fn);
  Error.stackTraceLimit = limit;
  const frame = /^\s*at (?:.* \()?(.+):(\d+):(\d+)\)?$/.exec(holder.stack?.split("\n")[1] ?? "");
  if (frame === null) return undefined;
  const [, file, row, column] = frame as unknown as [string, string, string, string];
  try {
    const fs = importSync<{ readFileSync: (path: string | URL, encoding: string) => string }>("node:fs");
    const text = fs.readFileSync(file.startsWith("file:") ? new URL(file) : file, "utf8");
    const position = text
      .split("\n")
      .slice(0, Number(row) - 1)
      .reduce((sum, line) => sum + line.length + 1, 0);
    let open = position + Number(column) - 1;
    while (/[\w$]/.test(text[open] ?? "")) open++;
    if (text[open] !== "(") open = text.lastIndexOf("(", open);
    let start = open;
    while (start > 0 && /[\w$.]/.test(text[start - 1] as string)) start--;
    if (start === open) return undefined;
    let end = open;
    let depth = 0;
    let quote = "";
    for (; end < text.length; end++) {
      const char = text[end] as string;
      if (quote !== "") {
        if (char === "\\") end++;
        else if (char === quote) quote = "";
      } else if (char === '"' || char === "'" || char === "`") quote = char;
      else if (char === "(") depth++;
      else if (char === ")" && --depth === 0) return text.slice(start, end + 1);
    }
  } catch {
    return undefined;
  }
  return undefined;
}

function innerOk(fn: Fn, args: unknown[]): void {
  if (args[0]) return;
  let message: unknown[];
  let generatedMessage = false;
  if (args.length === 0) {
    generatedMessage = true;
    message = ["No value argument passed to `assert.ok()`"];
  } else if (args.length === 1 || args[1] == null) {
    generatedMessage = true;
    const source = sourceOf(fn);
    message = source === undefined ? [] : [`The expression evaluated to a falsy value:\n\n  ${source}\n`];
  } else {
    message = args.slice(1);
  }
  throwFailure({ actual: args[0], expected: true, message, operator: "==", stackStartFn: fn, generatedMessage });
}

/** Throw an `AssertionError` when `value` is falsy. */
function assert(value: unknown, ...message: unknown[]): asserts value;
function assert(...args: unknown[]): void {
  innerOk(assert, args);
}

function ok(value: unknown, ...message: unknown[]): asserts value;
function ok(...args: unknown[]): void {
  innerOk(ok, args);
}

function fail(message?: string | Error): never {
  if (Error.isError(message)) throw message;
  const error = new AssertionError({ operator: "fail", stackStartFn: fail, message: message ?? "Failed" });
  if (message === undefined) error.generatedMessage = true;
  throw error;
}

/** The assertion `name` of two values that fails with `operator` when `passes` says no. */
function comparison(name: string, passes: (actual: unknown, expected: unknown) => boolean, operator = name) {
  const check = (...args: unknown[]): void => {
    if (args.length < 2) throw missingArgs();
    const [actual, expected, ...message] = args;
    if (!passes(actual, expected)) throwFailure({ actual, expected, message, operator, stackStartFn: check });
  };
  return Object.defineProperty(check, "name", { value: name });
}

const bothNaN = (a: unknown, b: unknown) => Number.isNaN(a) && Number.isNaN(b);
// biome-ignore lint/suspicious/noDoubleEquals: the loose equality of `assert.equal`.
const equal = comparison("equal", (a, b) => a == b || bothNaN(a, b), "==");
// biome-ignore lint/suspicious/noDoubleEquals: the loose equality of `assert.notEqual`.
const notEqual = comparison("notEqual", (a, b) => !(a == b || bothNaN(a, b)), "!=");
const strictEqual: <T>(actual: unknown, expected: T, ...message: unknown[]) => asserts actual is T = comparison(
  "strictEqual",
  Object.is,
);
const notStrictEqual = comparison("notStrictEqual", (a, b) => !Object.is(a, b));
const deepEqual = comparison("deepEqual", isDeepEqual);
const notDeepEqual = comparison("notDeepEqual", (a, b) => !isDeepEqual(a, b));
const deepStrictEqual: typeof strictEqual = comparison("deepStrictEqual", isDeepStrictEqual);
const notDeepStrictEqual = comparison("notDeepStrictEqual", (a, b) => !isDeepStrictEqual(a, b));

const isRegExp = (value: unknown): value is RegExp => value instanceof RegExp;

/** The keys of an expected error object, to show only those in the diff. */
class Comparison {
  constructor(object: Record<string, unknown>, keys: string[], actual?: Record<string, unknown>) {
    for (const key of keys) {
      if (!(key in object)) continue;
      const pattern = object[key];
      const matched = typeof actual?.[key] === "string" && isRegExp(pattern) && pattern.test(actual[key] as string);
      (this as Record<string, unknown>)[key] = matched ? actual?.[key] : pattern;
    }
  }
}

/** Check a thrown or rejected `actual` against `expected`, as `expectedException` of Node. */
function expectedException(actual: unknown, expected: unknown, message: string | undefined, fn: Fn): void {
  let generated = false;
  if (typeof expected !== "function") {
    if (isRegExp(expected)) {
      const text = String(actual);
      if (expected.exec(text) !== null) return;
      if (!message) {
        generated = true;
        message = `The input did not match the regular expression ${inspect(expected)}. Input:\n\n${inspect(text)}\n`;
      }
    } else if (typeof actual !== "object" || actual === null) {
      const error = new AssertionError({ actual, expected, message, operator: "deepStrictEqual", stackStartFn: fn });
      error.operator = fn.name;
      throw error;
    } else {
      const object = expected as Record<string, unknown>;
      const keys = Object.keys(object);
      if (expected instanceof Error) keys.push("name", "message");
      else if (keys.length === 0) throw invalidArgValue("error", expected, "may not be an empty object");
      const thrown = actual as Record<string, unknown>;
      for (const key of keys) {
        const pattern = object[key];
        if (typeof thrown[key] === "string" && isRegExp(pattern) && pattern.exec(thrown[key] as string) !== null)
          continue;
        if (key in thrown && isDeepStrictEqual(thrown[key], pattern)) continue;
        if (message) throwFailure({ actual, expected, message: [message], operator: fn.name, stackStartFn: fn });
        const error = new AssertionError({
          actual: new Comparison(thrown, keys),
          expected: new Comparison(object, keys, thrown),
          operator: "deepStrictEqual",
          stackStartFn: fn,
        });
        Object.assign(error, { actual, expected, operator: fn.name });
        throw error;
      }
      return;
    }
  } else if (expected.prototype !== undefined && actual instanceof expected) {
    return;
  } else if (Object.prototype.isPrototypeOf.call(Error, expected)) {
    if (!message) {
      generated = true;
      message = `The error is expected to be an instance of "${expected.name}". Received `;
      if (Error.isError(actual)) {
        const name = (actual.constructor as Fn | undefined)?.name || actual.name;
        message += expected.name === name ? "an error with identical name but a different prototype." : `"${name}"`;
        if (actual.message) message += `\n\nError message:\n\n${actual.message}`;
      } else {
        message += `"${inspect(actual, { depth: -1 })}"`;
      }
    }
  } else {
    const result = (expected as (this: object, value: unknown) => unknown).call({}, actual);
    if (result === true) return;
    if (!message) {
      generated = true;
      message = `The ${expected.name ? `"${expected.name}" ` : ""}validation function is expected to return "true". Received ${inspect(result)}`;
      if (Error.isError(actual)) message += `\n\nCaught error:\n\n${actual}`;
    }
  }
  const error = new AssertionError({ actual, expected, message, operator: fn.name, stackStartFn: fn });
  error.generatedMessage = generated;
  throw error;
}

function expectsError(fn: Fn, actual: unknown, error?: unknown, message?: unknown, ...rest: unknown[]): void {
  if (typeof error === "string") {
    if (message !== undefined || rest.length > 0) {
      throw invalidArgType("error", "of type function or an instance of Error, RegExp, or Object", error);
    }
    if (typeof actual === "object" && actual !== null) {
      if ((actual as Error).message === error) {
        throw ambiguous(
          "error/message",
          `The error message "${(actual as Error).message}" is identical to the message.`,
        );
      }
    } else if (actual === error) {
      throw ambiguous("error/message", `The error "${actual}" is identical to the message.`);
    }
    message = error;
    error = undefined;
  } else if (error != null && typeof error !== "object" && typeof error !== "function") {
    throw invalidArgType("error", "of type function or an instance of Error, RegExp, or Object", error);
  }
  if (actual === NO_EXCEPTION) {
    const name = (error as { name?: string } | undefined)?.name;
    const details = `${name ? ` (${name})` : ""}${message ? `: ${message}` : "."}`;
    const kind = fn === rejects ? "rejection" : "exception";
    throwFailure({
      actual: undefined,
      expected: error,
      operator: fn.name,
      message: [`Missing expected ${kind}${details}`],
      stackStartFn: fn,
    });
  }
  if (error) expectedException(actual, error, message as string | undefined, fn);
}

function hasMatchingError(actual: unknown, expected: unknown): boolean {
  if (typeof expected !== "function") {
    if (isRegExp(expected)) return expected.exec(String(actual)) !== null;
    throw invalidArgType("expected", "of type function or an instance of RegExp", expected);
  }
  if (expected.prototype !== undefined && actual instanceof expected) return true;
  if (Object.prototype.isPrototypeOf.call(Error, expected)) return false;
  return (expected as (this: object, value: unknown) => unknown).call({}, actual) === true;
}

function expectsNoError(fn: Fn, actual: unknown, error?: unknown, message?: unknown): void {
  if (actual === NO_EXCEPTION) return;
  if (typeof error === "string") {
    message = error;
    error = undefined;
  }
  if (!error || hasMatchingError(actual, error)) {
    const kind = fn === doesNotReject ? "rejection" : "exception";
    throwFailure({
      actual,
      expected: error,
      operator: fn.name,
      message: [
        `Got unwanted ${kind}${message ? `: ${message}` : "."}\nActual message: "${(actual as Error | undefined)?.message}"`,
      ],
      stackStartFn: fn,
    });
  }
  throw actual;
}

function thrownBy(fn: unknown): unknown {
  validateFunction(fn, "fn");
  try {
    fn();
  } catch (error) {
    return error;
  }
  return NO_EXCEPTION;
}

async function rejectionOf(promiseFn: unknown): Promise<unknown> {
  const isPromise = (value: unknown): value is Promise<unknown> =>
    value instanceof Promise ||
    (value !== null &&
      typeof value === "object" &&
      typeof (value as Promise<unknown>).then === "function" &&
      typeof (value as Promise<unknown>).catch === "function");
  let promise: unknown;
  if (typeof promiseFn === "function") {
    promise = promiseFn();
    if (!isPromise(promise)) {
      throw coded(
        TypeError,
        "ERR_INVALID_RETURN_VALUE",
        `Expected instance of Promise to be returned from the "promiseFn" function but got ${describe(promise)}.`,
      );
    }
  } else if (isPromise(promiseFn)) {
    promise = promiseFn;
  } else {
    throw invalidArgType("promiseFn", "of type function or an instance of Promise", promiseFn);
  }
  try {
    await promise;
  } catch (error) {
    return error;
  }
  return NO_EXCEPTION;
}

function throws(fn: unknown, ...args: unknown[]): void {
  expectsError(throws, thrownBy(fn), ...args);
}

async function rejects(promiseFn: unknown, ...args: unknown[]): Promise<void> {
  expectsError(rejects, await rejectionOf(promiseFn), ...args);
}

function doesNotThrow(fn: unknown, ...args: unknown[]): void {
  expectsNoError(doesNotThrow, thrownBy(fn), ...args);
}

async function doesNotReject(promiseFn: unknown, ...args: unknown[]): Promise<void> {
  expectsNoError(doesNotReject, await rejectionOf(promiseFn), ...args);
}

function ifError(error: unknown): void {
  if (error === null || error === undefined) return;
  let message = "ifError got unwanted exception: ";
  const thrown = error as Error;
  if (typeof error === "object" && typeof thrown.message === "string") {
    message += thrown.message.length === 0 && thrown.constructor ? thrown.constructor.name : thrown.message;
  } else {
    message += inspect(error);
  }
  const failure = new AssertionError({
    actual: error,
    expected: null,
    operator: "ifError",
    message,
    stackStartFn: ifError,
  });
  const original = thrown.stack;
  const start = typeof original === "string" ? original.indexOf("\n    at") : -1;
  if (start !== -1) {
    const frames = (original as string).slice(start + 1).split("\n");
    let own = (failure.stack ?? "").split("\n");
    for (const frame of frames) {
      const at = own.indexOf(frame);
      if (at !== -1) {
        own = own.slice(0, at);
        break;
      }
    }
    failure.stack = `${own.join("\n")}\n${frames.join("\n")}`;
  }
  throw failure;
}

function matching(fn: Fn, string: unknown, regexp: unknown, message: unknown[], match: boolean): void {
  if (!isRegExp(regexp)) throw invalidArgType("regexp", "an instance of RegExp", regexp);
  if (typeof string === "string" && (regexp.exec(string) !== null) === match) return;
  const generatedMessage = message.length === 0;
  if (!message[0]) {
    message[0] =
      typeof string !== "string"
        ? `The "string" argument must be of type string. Received type ${typeof string} (${inspect(string)})`
        : `${match ? "The input did not match" : "The input was expected to not match"} the regular expression ${inspect(regexp)}. Input:\n\n${inspect(string)}\n`;
  }
  throwFailure({ actual: string, expected: regexp, message, operator: fn.name, stackStartFn: fn, generatedMessage });
}

function match(string: unknown, regexp: unknown, ...message: unknown[]): void {
  matching(match, string, regexp, message, true);
}

function doesNotMatch(string: unknown, regexp: unknown, ...message: unknown[]): void {
  matching(doesNotMatch, string, regexp, message, false);
}

const methods = {
  ok,
  fail,
  equal,
  notEqual,
  deepEqual,
  notDeepEqual,
  deepStrictEqual,
  notDeepStrictEqual,
  strictEqual,
  notStrictEqual,
  match,
  doesNotMatch,
  throws,
  rejects,
  doesNotThrow,
  doesNotReject,
  ifError,
};

/** `assert.strict`: the assertions with the strict comparisons as the loose names. */
function strict(value: unknown, ...message: unknown[]): asserts value;
function strict(...args: unknown[]): void {
  innerOk(strict, args);
}

export type Assert = typeof assert &
  Omit<typeof methods, "ok" | "strictEqual" | "deepStrictEqual" | "ifError"> & {
    ok: typeof ok;
    strictEqual: typeof strictEqual;
    deepStrictEqual: typeof deepStrictEqual;
    ifError: typeof ifError;
    AssertionError: typeof AssertionError;
    strict: Assert;
  };

const exportedAssert: Assert = Object.assign(assert, { AssertionError }, methods) as Assert;
const strictAssert: Assert = Object.assign(strict, assert, {
  equal: strictEqual,
  deepEqual: deepStrictEqual,
  notEqual: notStrictEqual,
  notDeepEqual: notDeepStrictEqual,
}) as Assert;
strictAssert.strict = strictAssert;
exportedAssert.strict = strictAssert;

export default exportedAssert;
export {
  AssertionError,
  deepEqual,
  deepStrictEqual,
  doesNotMatch,
  doesNotReject,
  doesNotThrow,
  equal,
  fail,
  ifError,
  match,
  notDeepEqual,
  notDeepStrictEqual,
  notEqual,
  notStrictEqual,
  ok,
  rejects,
  strictAssert as strict,
  strictEqual,
  throws,
};
