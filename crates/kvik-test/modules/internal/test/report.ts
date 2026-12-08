/**
 * The events of a test run and the `spec` reporter of `node:test`, as `lib/internal/test_runner/reporter/spec.js` and
 * `reporter/utils.js` of Node 26 write them. A run of a file prints its own report; a child of `kvik test` sends its
 * events on stdout instead, and the runner prints them.
 */

import { relative } from "node:path";

/** The error of a failed test, as the reporter shows it: the text of `inspect`, and why the test failed. */
export interface ReportedError {
  /** `testCodeFailure`, `hookFailed`, `subtestsFailed`, `testTimeoutFailure`, `cancelledByParent`, and others. */
  readonly failureType: string;
  /** The text of the cause, as `util.inspect` gives it with `breakLength: Infinity`. */
  readonly inspected: string;
}

/** The data of the end of a test: its name, place, and result. */
export interface TestData {
  readonly name: string;
  readonly nesting: number;
  readonly file?: string;
  readonly line?: number;
  readonly column?: number;
  /** The reason of a skip, or `true`. */
  readonly skip?: string | true;
  /** The reason of a todo, or `true`. */
  readonly todo?: string | true;
  readonly details: {
    readonly duration_ms: number;
    readonly type: "test" | "suite";
    readonly cancelled: boolean;
    readonly error?: ReportedError;
  };
}

/** One event of a run. */
export type TestEvent =
  | { readonly type: "test:start"; readonly data: { readonly name: string; readonly nesting: number } }
  | { readonly type: "test:pass" | "test:fail"; readonly data: TestData }
  | { readonly type: "test:diagnostic"; readonly data: { readonly nesting: number; readonly message: string } }
  | { readonly type: "test:stdout" | "test:stderr"; readonly data: { readonly message: string } };

/** The mark before each event that a child of `kvik test` writes on stdout, and the end of the event: a line break. */
export const EVENT_MARK = "\u001ekvik:test:";

/** The counts of the summary of a run. */
export interface Counters {
  tests: number;
  suites: number;
  pass: number;
  fail: number;
  cancelled: number;
  skipped: number;
  todo: number;
}

/** No counts yet. */
export function counters(): Counters {
  return { tests: 0, suites: 0, pass: 0, fail: 0, cancelled: 0, skipped: 0, todo: 0 };
}

/**
 * Count a test that ended, as `countCompletedTest` of Node does.
 *
 * @param counts The counts.
 * @param data The end of the test.
 * @param passed Whether it passed.
 * @returns Whether the run still succeeds.
 */
export function count(counts: Counters, data: TestData, passed: boolean): boolean {
  if (data.details.type === "suite") {
    counts.suites++;
    return passed || data.todo !== undefined;
  }
  counts.tests++;
  if (data.skip !== undefined) counts.skipped++;
  else if (data.todo !== undefined) counts.todo++;
  else if (data.details.cancelled) counts.cancelled++;
  else if (!passed) counts.fail++;
  else counts.pass++;
  return passed || data.skip !== undefined || data.todo !== undefined;
}

/** The colors of Node's reporter, or empty texts when the output gets none. */
interface Colors {
  readonly red: string;
  readonly green: string;
  readonly yellow: string;
  readonly blue: string;
  readonly gray: string;
  readonly white: string;
}

const NO_COLORS: Colors = { red: "", green: "", yellow: "", blue: "", gray: "", white: "" };

/** Whether stdout gets colors, as `shouldColorize` of Node decides. */
function colorsOfStdout(): Colors {
  const env = process.env;
  const forced = env.FORCE_COLOR;
  const wanted =
    forced !== undefined
      ? forced !== "0" && forced !== "false"
      : env.NO_COLOR === undefined && env.NODE_DISABLE_COLORS === undefined && process.stdout.isTTY === true;
  return wanted
    ? {
        red: "\u001b[31m",
        green: "\u001b[32m",
        yellow: "\u001b[33m",
        blue: "\u001b[34m",
        gray: "\u001b[90m",
        white: "\u001b[39m",
      }
    : NO_COLORS;
}

const SYMBOLS = {
  fail: "✖ ",
  pass: "✔ ",
  info: "ℹ ",
  arrow: "▶ ",
  skip: "﹣ ",
  warning: "⚠ ",
} as const;

/** The indentation of `nesting`. */
const indent = (nesting: number): string => "  ".repeat(nesting);

/** The `spec` reporter: each event gives the text to print. `summary` gives the summary and the list of failed tests. */
export class SpecReporter {
  readonly #colors = colorsOfStdout();
  readonly #cwd = process.cwd();
  /** The starts that wait for their end, the newest first. */
  readonly #stack: { readonly name: string; readonly nesting: number }[] = [];
  readonly #failed: TestData[] = [];

  /** The text of `event`. */
  event(event: TestEvent): string {
    switch (event.type) {
      case "test:start":
        this.#stack.unshift(event.data);
        return "";
      case "test:pass":
      case "test:fail":
        if (event.type === "test:fail" && event.data.details.error?.failureType !== "subtestsFailed") {
          this.#failed.push(event.data);
        }
        return this.#end(event.type, event.data);
      case "test:diagnostic":
        return `${this.#colors.blue}${indent(event.data.nesting)}${SYMBOLS.info}${event.data.message}${this.#colors.white}\n`;
      case "test:stdout":
      case "test:stderr":
        return event.data.message;
    }
  }

  /** The line of the end of a test, after a line for each parent that has no line yet. */
  #end(type: "test:pass" | "test:fail", data: TestData): string {
    this.#stack.shift();
    let prefix = "";
    while (this.#stack.length > 0) {
      const parent = this.#stack.pop() as { readonly name: string; readonly nesting: number };
      prefix += `${indent(parent.nesting)}${SYMBOLS.arrow}${parent.name}\n`;
    }
    return `${this.#line(type, data, false, prefix, indent(data.nesting))}\n`;
  }

  /** The line of a test, as `formatTestReport` of Node writes it. */
  #line(type: "test:pass" | "test:fail", data: TestData, withError: boolean, prefix: string, space: string): string {
    const colors = this.#colors;
    let color: string = type === "test:fail" ? colors.red : colors.green;
    let symbol: string = type === "test:fail" ? SYMBOLS.fail : SYMBOLS.pass;
    const duration = data.details.duration_ms ? ` ${colors.gray}(${data.details.duration_ms}ms)${colors.white}` : "";
    let title = `${data.name}${duration}`;
    if (data.skip !== undefined) {
      title += ` # ${typeof data.skip === "string" && data.skip.length > 0 ? data.skip : "SKIP"}`;
      color = colors.gray;
      symbol = SYMBOLS.skip;
    } else if (data.todo !== undefined) {
      title += ` # ${typeof data.todo === "string" && data.todo.length > 0 ? data.todo : "TODO"}`;
      if (type === "test:fail") {
        color = colors.yellow;
        symbol = SYMBOLS.warning;
      }
    }
    const error = data.details.error;
    const shown =
      withError && error !== undefined ? `\n${space}  ${error.inspected.split(/\r?\n/).join(`\n${space}  `)}\n` : "";
    return `${prefix}${space}${color}${symbol}${title}${colors.white}${shown}`;
  }

  /** The summary of `counts` and of `duration`, then the list of the failed tests. */
  summary(counts: Counters, duration: number): string {
    const lines = [
      `tests ${counts.tests}`,
      `suites ${counts.suites}`,
      `pass ${counts.pass}`,
      `fail ${counts.fail}`,
      `cancelled ${counts.cancelled}`,
      `skipped ${counts.skipped}`,
      `todo ${counts.todo}`,
      `duration_ms ${duration}`,
    ];
    const colors = this.#colors;
    return lines.map((line) => `${colors.blue}${SYMBOLS.info}${line}${colors.white}\n`).join("") + this.#failures();
  }

  /** The list of the failed tests, each with its place and its error. */
  #failures(): string {
    if (this.#failed.length === 0) return "";
    const colors = this.#colors;
    const lines = [`\n${colors.red}${SYMBOLS.fail}failing tests:${colors.white}\n`];
    for (const data of this.#failed) {
      if (data.file !== undefined) lines.push(`test at ${relative(this.#cwd, data.file)}:${data.line}:${data.column}`);
      lines.push(this.#line("test:fail", data, true, "", ""));
    }
    this.#failed.length = 0;
    return lines.join("\n");
  }
}
