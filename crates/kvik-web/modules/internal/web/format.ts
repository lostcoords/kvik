/**
 * Shared `util.format` and `util.formatWithOptions` implementation used by both `console` and `node:util`.
 */

import { importSync } from "kvik:internal/native";
import type * as Inspector from "kvik:internal/web/inspect";
import type { InspectOptions } from "kvik:internal/web/inspect";

let inspector: typeof Inspector | undefined;

/** `kvik:internal/web/inspect`, loaded at its first use, so a program that prints only strings does not load it. */
export function inspectorModule(): typeof Inspector {
  inspector ??= importSync<typeof Inspector>("kvik:internal/web/inspect");
  return inspector;
}

/** `inspect` of `kvik:internal/web/inspect`, which loads that module at its first call. */
export function inspect(...args: Parameters<typeof Inspector.inspect>): string {
  return inspectorModule().inspect(...args);
}

/** The names of the global classes, whose `toString` `%s` does not call, as Node keeps them. */
const BUILT_INS = new Set(Object.getOwnPropertyNames(globalThis).filter((name) => /^[A-Z][a-zA-Z0-9]+$/.test(name)));

/** Whether the `toString` of `value` is the one of a global class, so `%s` shows `value` as `inspect` does. */
function hasBuiltInToString(value: object): boolean {
  if (typeof (value as { toString?: unknown }).toString !== "function") return true;
  if (Object.hasOwn(value, "toString")) return false;
  let pointer: object | null = value;
  do {
    pointer = Object.getPrototypeOf(pointer);
  } while (pointer !== null && !Object.hasOwn(pointer, "toString"));
  const owner: unknown = pointer === null ? undefined : Object.getOwnPropertyDescriptor(pointer, "constructor")?.value;
  return typeof owner === "function" && BUILT_INS.has(owner.name);
}

/** A number as Node writes it in a directive: `-0` keeps its sign. */
function numberText(value: number): string {
  return Object.is(value, -0) ? "-0" : `${value}`;
}

/** The text of `value` for the directive `%` + `directive`, as `util.formatWithOptions` of Node gives it. */
function directiveText(directive: string, value: unknown, options: InspectOptions): string {
  switch (directive) {
    case "s":
      if (typeof value === "number") return numberText(value);
      if (typeof value === "bigint") return `${value}n`;
      if (typeof value !== "object" || value === null || !hasBuiltInToString(value)) return String(value);
      return inspect(value, { ...options, depth: 0, colors: false });
    case "j":
      try {
        return `${JSON.stringify(value)}`;
      } catch (error) {
        if (error instanceof TypeError && /circular|cycle/i.test(error.message)) return "[Circular]";
        throw error;
      }
    case "d":
      if (typeof value === "bigint") return `${value}n`;
      return typeof value === "symbol" ? "NaN" : numberText(Number(value));
    case "i":
      if (typeof value === "bigint") return `${value}n`;
      // biome-ignore lint/correctness/useParseIntRadix: `%i` parses as `parseInt` does with no radix, so `0x10` is 16.
      return typeof value === "symbol" ? "NaN" : numberText(Number.parseInt(value as string));
    case "f":
      return typeof value === "symbol" ? "NaN" : numberText(Number.parseFloat(value as string));
    case "o":
      return inspect(value, { ...options, showHidden: true, showProxy: true, depth: 4 });
    case "O":
      return inspect(value, options);
    default:
      return "";
  }
}

/**
 * Format `args` with `options`, as `util.formatWithOptions` of Node does: a first string with `%s`, `%d`, `%i`, `%f`,
 * `%j`, `%o`, `%O`, `%c` (no output), and `%%`, then each other argument separated by spaces.
 */
export function formatWithOptions(options: InspectOptions, ...args: unknown[]): string {
  const first = args[0];
  let index = 0;
  let text = "";
  let join = "";
  if (typeof first === "string") {
    if (args.length === 1) return first;
    let last = 0;
    for (let position = 0; position < first.length - 1; position++) {
      if (first.charCodeAt(position) !== 37) continue;
      position += 1;
      const directive = first[position] as string;
      if (index + 1 === args.length) {
        if (directive === "%") {
          text += first.slice(last, position);
          last = position + 1;
        }
        continue;
      }
      if (directive === "%") {
        text += first.slice(last, position);
        last = position + 1;
        continue;
      }
      if (!"sjdOoifc".includes(directive)) continue;
      index += 1;
      text += first.slice(last, position - 1) + directiveText(directive, args[index], options);
      last = position + 1;
    }
    if (last !== 0) {
      index += 1;
      join = " ";
      if (last < first.length) text += first.slice(last);
    }
  }
  for (; index < args.length; index++) {
    const value = args[index];
    text += join + (typeof value === "string" ? value : inspect(value, options));
    join = " ";
  }
  return text;
}

/** Format `args` with default inspect options, as `util.format` of Node does. */
export function format(...args: unknown[]): string {
  return formatWithOptions({}, ...args);
}
