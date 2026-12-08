/**
 * The global `console`, with the methods of the Console Standard. Each call sends at most one entry to the console
 * function of the host. `kvik:internal/web` installs the object.
 */
import { writeConsole } from "kvik:internal/native";
import { format as formatArgs, inspect, inspectorModule } from "kvik:internal/web/format";
import type { InspectOptions } from "kvik:internal/web/inspect";

/** The level of an entry, as the host shows it. */
type ConsoleLevel = "debug" | "info" | "warn" | "error";

/** Format an argument array using the shared formatter. */
function format(args: readonly unknown[]): string {
  return formatArgs(...args);
}

/** The number of open groups. */
let depth = 0;
/** The calls of `count` by label. */
const counts = new Map<string, number>();
/** The start of each timer by label. */
const timers = new Map<string, number>();

/** Write `text` at `level`, with two spaces before each line for each open group. */
function write(level: ConsoleLevel, text: string): void {
  const indent = "  ".repeat(depth);
  writeConsole(level, indent === "" ? text : text.replace(/^/gm, indent));
}

/** The method `name` of `console`, which writes its entry at `level`. */
function method(name: string, level: ConsoleLevel): (...data: unknown[]) => void {
  const entry = (...data: unknown[]) => write(level, format(data));
  return Object.defineProperty(entry, "name", { value: name });
}

/** The label of a counter or a timer. */
function labelOf(label: unknown): string {
  return label === undefined ? "default" : String(label);
}

/** The time of the timer `label` since its start, or a warning when it does not exist. */
function timeLog(label: string, data: readonly unknown[]): void {
  const start = timers.get(label);
  if (start === undefined) {
    write("warn", `Timer '${label}' does not exist`);
    return;
  }
  const elapsed = `${label}: ${(performance.now() - start).toFixed(3)}ms`;
  write("info", data.length === 0 ? elapsed : `${elapsed} ${format(data)}`);
}

/** A group of entries: the entry of `data`, when there is some, and one more indent. */
function group(...data: unknown[]): void {
  if (data.length > 0) write("debug", format(data));
  depth += 1;
}

/** The text table of the items of `data`, an array or an object. Another value writes as `log`. */
function table(data: unknown = undefined, properties: readonly string[] | undefined = undefined): void {
  if (typeof data !== "object" || data === null) {
    write("debug", format([data]));
    return;
  }
  const items = Object.entries(data);
  const columns: string[] = [];
  let values = false;
  for (const [, item] of items) {
    if (typeof item === "object" && item !== null) {
      for (const key of Object.keys(item)) if (!columns.includes(key)) columns.push(key);
    } else {
      values = true;
    }
  }
  const shown = properties === undefined ? columns : [...properties];
  const header = ["(index)", ...shown, ...(values && properties === undefined ? ["Values"] : [])];
  const body = items.map((row) => {
    const [index, item] = row;
    const record = typeof item === "object" && item !== null ? (item as Record<string, unknown>) : undefined;
    const cells = shown.map((key) => (record !== undefined && Object.hasOwn(record, key) ? inspect(record[key]) : ""));
    return [index, ...cells, ...(header.length > shown.length + 1 ? [record === undefined ? inspect(item) : ""] : [])];
  });
  write("debug", renderTable(header, body));
}

/** `text` with spaces after it up to `width` columns. */
function pad(text: string, width: number, displayWidth: (text: string) => number): string {
  return text + " ".repeat(Math.max(0, width - displayWidth(text)));
}

/** Render `header` and `body` as a box table. */
function renderTable(header: readonly string[], body: readonly (readonly string[])[]): string {
  const { displayWidth } = inspectorModule();
  const rows = [header, ...body];
  const widths = header.map((_, column) => Math.max(...rows.map((row) => displayWidth(row[column] ?? ""))));
  const line = (left: string, middle: string, right: string) =>
    `${left}${widths.map((width) => "─".repeat(width + 2)).join(middle)}${right}`;
  const row = (cells: readonly string[]) =>
    `│${widths.map((width, column) => ` ${pad(cells[column] ?? "", width, displayWidth)} `).join("│")}│`;
  return [line("┌", "┬", "┐"), row(header), line("├", "┼", "┤"), ...body.map(row), line("└", "┴", "┘")].join("\n");
}

/** The global `console`. `log` writes a debug entry. */
export const console = {
  log: method("log", "debug"),
  debug: method("debug", "debug"),
  info: method("info", "info"),
  warn: method("warn", "warn"),
  error: method("error", "error"),
  assert(condition: unknown = undefined, ...data: unknown[]): void {
    if (condition) return;
    const [first, ...rest] = data;
    const message = typeof first === "string" ? [`Assertion failed: ${first}`, ...rest] : ["Assertion failed", ...data];
    write("error", format(message));
  },
  clear(): void {
    depth = 0;
  },
  count(label?: string): void {
    const name = labelOf(label);
    const count = (counts.get(name) ?? 0) + 1;
    counts.set(name, count);
    write("info", `${name}: ${count}`);
  },
  countReset(label?: string): void {
    const name = labelOf(label);
    if (!counts.has(name)) {
      write("warn", `Count for '${name}' does not exist`);
      return;
    }
    counts.set(name, 0);
  },
  dir(item?: unknown, options?: InspectOptions): void {
    write("debug", inspect(item, { ...options, customInspect: false }));
  },
  dirxml: method("dirxml", "debug"),
  group,
  groupCollapsed: Object.defineProperty((...data: unknown[]) => group(...data), "name", { value: "groupCollapsed" }),
  groupEnd(): void {
    depth = Math.max(0, depth - 1);
  },
  table,
  time(label?: string): void {
    const name = labelOf(label);
    if (timers.has(name)) {
      write("warn", `Timer '${name}' already exists`);
      return;
    }
    timers.set(name, performance.now());
  },
  timeLog(label?: string, ...data: unknown[]): void {
    timeLog(labelOf(label), data);
  },
  timeEnd(label?: string): void {
    const name = labelOf(label);
    timeLog(name, []);
    timers.delete(name);
  },
  trace(...data: unknown[]): void {
    const error = new Error();
    const frames = String(error.stack ?? "")
      .split("\n")
      .filter((line) => /^\s+at /.test(line))
      .slice(1)
      .join("\n")
      .trimEnd();
    const head = data.length === 0 ? "Trace" : `Trace: ${format(data)}`;
    write("error", frames === "" ? head : `${head}\n${frames}`);
  },
} satisfies typeof globalThis.console;
