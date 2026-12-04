/**
 * The text of a value, as `Deno.inspect` gives it without colors: the same layout, the same line breaks at 80
 * columns, the same grouping of short array items into columns, and the same options. `console` and `kvik:assert`
 * use it. The source of the algorithm: https://github.com/denoland/deno/blob/main/ext/web/console/inspect.rs (MIT
 * license, the Deno authors), a port of `util.inspect` of Node.
 */

import { promiseState } from "kvik:internal/web/native";

/** The options of `inspect`, with the names and the defaults of `Deno.inspect`. */
export interface InspectOptions {
  /** The depth of nested objects that the text shows. A deeper object shows as `[Object]`. The default is 4. */
  depth?: number;
  /** Sort the entries of an object, a map, and a set by their text. */
  sorted?: boolean;
  /** Put a comma after the last entry of a value on many lines. */
  trailingComma?: boolean;
  /** Join up to this count of inner levels on one line, or put each entry on its own line with `false`. */
  compact?: boolean | number;
  /** The most items of an array, a map, or a set. The default is 100. */
  iterableLimit?: number;
  /** Show the value of each getter. */
  getters?: boolean;
  /** The most characters of a string. The default is 10000. */
  strAbbreviateSize?: number;
  /** The width of a line. The default is 80. */
  breakLength?: number;
}

/** The state of one call of `inspect`. */
interface Context {
  readonly depth: number;
  readonly sorted: boolean;
  readonly trailingComma: boolean;
  readonly compact: boolean | number;
  readonly iterableLimit: number;
  readonly getters: boolean;
  readonly strAbbreviateSize: number;
  readonly breakLength: number;
  indentationLevel: number;
  currentDepth: number;
  readonly seen: unknown[];
  readonly circular: Map<unknown, number>;
}

/** How the entries of a value join: as the properties of an object, or as the items of an array. */
type Kind = "object" | "array" | "arrayExtras";

/** The quotes of a string, in the order of their choice. */
const QUOTES = ['"', "'", "`"];

/** The shortest string that `inspect` can split at its line breaks. */
const MIN_LINE_LENGTH = 16;

/**
 * The text of `value`, as `Deno.inspect` gives it.
 *
 * @param value The value.
 * @param options The options of `Deno.inspect`.
 * @returns The text.
 */
export function inspect(value: unknown, options: InspectOptions = {}): string {
  const context: Context = {
    depth: options.depth ?? 4,
    sorted: options.sorted ?? false,
    trailingComma: options.trailingComma ?? false,
    compact: options.compact ?? 3,
    iterableLimit: options.iterableLimit ?? 100,
    getters: options.getters ?? false,
    strAbbreviateSize: options.strAbbreviateSize ?? 10_000,
    breakLength: options.breakLength ?? 80,
    indentationLevel: 0,
    currentDepth: 0,
    seen: [],
    circular: new Map(),
  };
  return formatValue(context, value, 0);
}

/**
 * The text of `value` at the depth `recurseTimes`.
 *
 * @param context The state of the call.
 * @param value The value.
 * @param recurseTimes The depth of the value.
 * @returns The text.
 */
function formatValue(context: Context, value: unknown, recurseTimes: number): string {
  if (value === null) return "null";
  if (typeof value !== "object" && typeof value !== "function") return formatPrimitive(context, value);
  if (context.seen.includes(value)) {
    let index = context.circular.get(value);
    if (index === undefined) {
      index = context.circular.size + 1;
      context.circular.set(value, index);
    }
    return `[Circular *${index}]`;
  }
  return formatRaw(context, value, recurseTimes);
}

/**
 * The text of a value that is no object.
 *
 * @param context The state of the call.
 * @param value The value.
 * @returns The text.
 */
function formatPrimitive(context: Context, value: unknown): string {
  switch (typeof value) {
    case "string":
      return formatString(context, value);
    case "number":
      return formatNumber(value);
    case "bigint":
      return `${value}n`;
    case "symbol":
      return formatSymbol(value);
    default:
      return String(value);
  }
}

/**
 * The text of a number. `-0` keeps its sign.
 *
 * @param value The number.
 * @returns The text.
 */
function formatNumber(value: number): string {
  return Object.is(value, -0) ? "-0" : String(value);
}

/**
 * A quoted string. A string past `strAbbreviateSize` gets cut, and a long string with line breaks gets one part on each
 * line.
 *
 * @param context The state of the call.
 * @param value The string.
 * @returns The text.
 */
function formatString(context: Context, value: string): string {
  let text = value;
  let trailer = "";
  if (text.length > context.strAbbreviateSize) {
    const remaining = text.length - context.strAbbreviateSize;
    text = text.slice(0, context.strAbbreviateSize);
    trailer = `... ${remaining} more character${remaining > 1 ? "s" : ""}`;
  }
  if (
    context.compact !== true &&
    text.length > MIN_LINE_LENGTH &&
    text.length > context.breakLength - context.indentationLevel - 4
  ) {
    const parts = text.split(/(?<=\n)/);
    return parts.map(quote).join(` +\n${" ".repeat(context.indentationLevel + 2)}`) + trailer;
  }
  return quote(text) + trailer;
}

/**
 * `text` in the first quote that it does not hold, with its escapes.
 *
 * @param text The text.
 * @returns The quoted text.
 */
function quote(text: string): string {
  const mark = QUOTES.find((candidate) => !text.includes(candidate)) ?? '"';
  let escaped = "";
  for (const character of text) {
    if (character === mark || character === "\\") escaped += "\\";
    escaped += character;
  }
  return `${mark}${escapeSequences(escaped)}${mark}`;
}

/**
 * `text` with an escape for each control character.
 *
 * @param text The text.
 * @returns The escaped text.
 */
function escapeSequences(text: string): string {
  const names: Readonly<Record<string, string>> = {
    "\b": "\\b",
    "\f": "\\f",
    "\n": "\\n",
    "\r": "\\r",
    "\t": "\\t",
    "\v": "\\v",
  };
  let escaped = "";
  for (const character of text) {
    const code = character.charCodeAt(0);
    const control = code <= 0x1f || (code >= 0x7f && code <= 0x9f);
    escaped += control ? (names[character] ?? `\\x${code.toString(16).padStart(2, "0")}`) : character;
  }
  return escaped;
}

/**
 * The text of a symbol. A description that is not a plain name gets quotes.
 *
 * @param symbol The symbol.
 * @returns The text.
 */
function formatSymbol(symbol: symbol): string {
  const description = symbol.description;
  if (description === undefined || /^[A-Za-z_][A-Za-z0-9_.]*$/.test(description)) return symbol.toString();
  return `Symbol(${quote(description)})`;
}

/**
 * The name of the constructor of `value`: the name of the first constructor along the prototypes whose instance
 * `value` is, or `null` for an object with no prototype.
 *
 * @param value The object.
 * @returns The name, or `null`.
 */
function constructorName(value: object): string | null {
  let current: object | null = value;
  while (current !== null) {
    const descriptor = Object.getOwnPropertyDescriptor(current, "constructor");
    const owner: unknown = descriptor?.value;
    if (typeof owner === "function" && owner.name !== "" && value instanceof owner) {
      return owner.name;
    }
    current = Object.getPrototypeOf(current);
  }
  return null;
}

/**
 * The prefix of a value: its constructor, its size, and its tag.
 *
 * @param className The name of the constructor, or `null`.
 * @param tag The tag, or `""`.
 * @param fallback The name for a value with no prototype.
 * @param size The size, such as `(3)`, or `""`.
 * @returns The prefix, with a space at its end.
 */
function prefixOf(className: string | null, tag: string, fallback: string, size = ""): string {
  if (className === null) {
    return tag !== "" && fallback !== tag
      ? `[${fallback}${size}: null prototype] [${tag}] `
      : `[${fallback}${size}: null prototype] `;
  }
  return tag !== "" && className !== tag ? `${className}${size} [${tag}] ` : `${className}${size} `;
}

/**
 * The own enumerable keys of `value` that `inspect` shows: the strings, then the symbols.
 *
 * @param value The object.
 * @param skipIndexes Leave out the keys that are array indexes.
 * @returns The keys.
 */
function keysOf(value: object, skipIndexes = false): (string | symbol)[] {
  const names = Object.keys(value).filter((key) => !skipIndexes || !/^(0|[1-9][0-9]*)$/.test(key));
  const symbols = Object.getOwnPropertySymbols(value).filter((key) =>
    Object.prototype.propertyIsEnumerable.call(value, key),
  );
  return [...names, ...symbols];
}

/** The text of a value before its entries, and the entries that its kind gives. */
interface Shape {
  base: string;
  braces: [string, string];
  kind: Kind;
  keys: (string | symbol)[];
  entries: (recurseTimes: number) => string[];
}

/**
 * The text of an object: its prefix, its entries, and its properties.
 *
 * @param context The state of the call.
 * @param value The object.
 * @param recurseTimes The depth of the value.
 * @returns The text.
 */
function formatRaw(context: Context, value: object, recurseTimes: number): string {
  const className = constructorName(value);
  const tagValue: unknown = Reflect.get(value, Symbol.toStringTag);
  const tag = typeof tagValue === "string" ? tagValue : "";
  const shape = shapeOf(context, value, className, tag, recurseTimes);
  if (typeof shape === "string") return shape;

  if (recurseTimes > context.depth) {
    const name = styleOf(value, className, tag).slice(0, -1);
    return className === null ? name : `[${name}]`;
  }
  const depth = recurseTimes + 1;
  context.seen.push(value);
  context.currentDepth = depth;
  const output = shape.entries(depth);
  for (const key of shape.keys) output.push(formatProperty(context, value, depth, key, shape.kind));
  context.seen.pop();

  const reference = context.circular.get(value);
  let base = shape.base;
  const braces: [string, string] = [...shape.braces];
  if (reference !== undefined) {
    if (context.compact !== true) base = base === "" ? `<ref *${reference}>` : `<ref *${reference}> ${base}`;
    else braces[0] = `<ref *${reference}> ${braces[0]}`;
  }
  if (context.sorted) {
    if (shape.kind === "object") output.sort();
    else if (shape.keys.length > 1) {
      const tail = output.splice(output.length - shape.keys.length).sort();
      output.push(...tail);
    }
  }
  return reduceToSingleString(context, output, base, braces, shape.kind, depth, value);
}

/**
 * The shape of `value`, or its whole text when it has no entries to show.
 *
 * @param context The state of the call.
 * @param value The object.
 * @param className The name of its constructor, or `null`.
 * @param tag Its tag, or `""`.
 * @param recurseTimes The depth of the value.
 * @returns The shape, or the text.
 */
function shapeOf(
  context: Context,
  value: object,
  className: string | null,
  tag: string,
  recurseTimes: number,
): Shape | string {
  const none = (): string[] => [];
  if (Array.isArray(value)) {
    const prefix = className !== "Array" || tag !== "" ? prefixOf(className, tag, "Array", `(${value.length})`) : "";
    const keys = keysOf(value, true);
    if (value.length === 0 && keys.length === 0) return `${prefix}[]`;
    return {
      base: "",
      braces: [`${prefix}[`, "]"],
      kind: "arrayExtras",
      keys,
      entries: (depth) => formatArray(context, value, depth),
    };
  }
  if (value instanceof Set || value instanceof Map) {
    const type = value instanceof Set ? "Set" : "Map";
    const prefix = prefixOf(className, tag, type, `(${value.size})`);
    const keys = keysOf(value);
    if (value.size === 0 && keys.length === 0) return `${prefix}{}`;
    return {
      base: "",
      braces: [`${prefix}{`, "}"],
      kind: "object",
      keys,
      entries: (depth) => formatCollection(context, value, depth),
    };
  }
  if (ArrayBuffer.isView(value) && !(value instanceof DataView)) {
    const items = value as unknown as ArrayLike<number | bigint>;
    const prefix = prefixOf(className, tag, "", `(${items.length})`);
    const keys = keysOf(value, true);
    if (items.length === 0 && keys.length === 0) return `${prefix}[]`;
    return {
      base: "",
      braces: [`${prefix}[`, "]"],
      kind: "arrayExtras",
      keys,
      entries: () => formatTypedArray(context, items),
    };
  }

  let keys = keysOf(value);
  const braces: [string, string] = ["{", "}"];
  if (className === "Object") {
    if (tag !== "") braces[0] = `${prefixOf(className, tag, "Object")}{`;
    if (keys.length === 0) return `${braces[0]}}`;
    return { base: "", braces, kind: "object", keys, entries: none };
  }
  let base = "";
  if (typeof value === "function") {
    base = functionBase(value, className, tag);
    if (keys.length === 0) return base;
  } else if (value instanceof RegExp) {
    base = String(value);
    const prefix = prefixOf(className, tag, "RegExp");
    if (prefix !== "RegExp ") base = `${prefix}${base}`;
    if (keys.length === 0 || recurseTimes > context.depth) return base;
  } else if (value instanceof Date) {
    base = Number.isNaN(value.getTime()) ? "Invalid Date" : value.toISOString();
    const prefix = prefixOf(className, tag, "Date");
    if (prefix !== "Date ") base = `${prefix}${base}`;
    if (keys.length === 0) return base;
  } else if (value instanceof Error) {
    base = errorBase(value);
    const text = base;
    keys = keys.filter((key) => {
      const own: unknown = Reflect.get(value, key);
      return !(["name", "message", "stack"].includes(String(key)) && typeof own === "string" && text.includes(own));
    });
    if (keys.length === 0) return base;
  } else if (value instanceof ArrayBuffer || value instanceof SharedArrayBuffer) {
    const prefix = prefixOf(className, tag, value instanceof ArrayBuffer ? "ArrayBuffer" : "SharedArrayBuffer");
    braces[0] = `${prefix}{`;
    keys = ["byteLength", ...keys];
    return { base, braces, kind: "object", keys, entries: () => [formatBufferBytes(context, value)] };
  } else if (value instanceof DataView) {
    braces[0] = `${prefixOf(className, tag, "DataView")}{`;
    keys = ["byteLength", "byteOffset", "buffer", ...keys];
  } else if (value instanceof Promise) {
    braces[0] = `${prefixOf(className, tag, "Promise")}{`;
    return { base, braces, kind: "object", keys, entries: (depth) => [formatPromise(context, value, depth)] };
  } else if (value instanceof WeakSet || value instanceof WeakMap) {
    braces[0] = `${prefixOf(className, tag, value instanceof WeakSet ? "WeakSet" : "WeakMap")}{`;
    return { base, braces, kind: "object", keys, entries: () => ["<items unknown>"] };
  } else if (isBoxed(value)) {
    const primitive: unknown = value.valueOf();
    if (typeof primitive === "string") keys = keys.slice(primitive.length);
    const type = boxedType(primitive);
    base = `[${type}${type === className ? "" : className === null ? " (null prototype)" : ` (${className})`}: ${formatPrimitive({ ...context, compact: true }, primitive)}]`;
    if (tag !== "" && tag !== className) base += ` [${tag}]`;
    if (keys.length === 0) return base;
  } else {
    const style = styleOf(value, className, tag);
    if (keys.length === 0) return `${style}{}`;
    braces[0] = `${style}{`;
  }
  return { base, braces, kind: "object", keys, entries: none };
}

/**
 * The prefix of an object of another kind: its constructor and its tag.
 *
 * @param value The object.
 * @param className The name of its constructor, or `null`.
 * @param tag Its tag, or `""`.
 * @returns The prefix, with a space at its end.
 */
function styleOf(value: object, className: string | null, tag: string): string {
  let fallback = "";
  if (className === null) {
    fallback = Array.isArray(value) ? "Array" : "Object";
    if (fallback === tag) fallback = "Object";
  }
  return prefixOf(className, tag, fallback);
}

/**
 * Whether `value` is a boxed primitive, such as `new Number(1)`.
 *
 * @param value The object.
 * @returns Whether it is one.
 */
function isBoxed(value: object): value is { valueOf: () => unknown } {
  return (
    value instanceof Number ||
    value instanceof String ||
    value instanceof Boolean ||
    value instanceof BigInt ||
    value instanceof Symbol
  );
}

/**
 * The type of a boxed primitive.
 *
 * @param primitive The primitive in the box.
 * @returns The name of its type.
 */
function boxedType(primitive: unknown): string {
  switch (typeof primitive) {
    case "number":
      return "Number";
    case "string":
      return "String";
    case "boolean":
      return "Boolean";
    case "bigint":
      return "BigInt";
    default:
      return "Symbol";
  }
}

/**
 * The text of a function or a class.
 *
 * @param value The function.
 * @param className The name of its constructor, or `null`.
 * @param tag Its tag, or `""`.
 * @returns The text.
 */
function functionBase(value: { readonly name: string }, className: string | null, tag: string): string {
  const source = Function.prototype.toString.call(value);
  if (source.startsWith("class") && source.endsWith("}")) {
    const name = Object.hasOwn(value, "name") && value.name !== "" ? value.name : "(anonymous)";
    let base = `class ${name}`;
    if (className !== null && className !== "Function") base += ` [${className}]`;
    if (tag !== "" && className !== tag) base += ` [${tag}]`;
    const parent: unknown = Object.getPrototypeOf(value);
    if (className === null) base += " extends [null prototype]";
    else if (typeof parent === "function" && parent.name !== "") base += ` extends ${parent.name}`;
    return `[${base}]`;
  }
  const type = tag.endsWith("Function") ? tag : "Function";
  let base = `[${type}${className === null ? " (null prototype)" : ""}`;
  base += value.name === "" ? " (anonymous)]" : `: ${value.name}]`;
  if (className !== null && className !== type) base += ` ${className}`;
  if (tag !== "" && className !== tag) base += ` [${tag}]`;
  return base;
}

/**
 * The text of an error: its name, its message, and its stack, or the name and the message in brackets without a stack.
 *
 * @param error The error.
 * @returns The text.
 */
function errorBase(error: Error): string {
  const head = error.message === "" ? String(error.name) : `${error.name}: ${error.message}`;
  const stack = typeof error.stack === "string" ? error.stack.trimEnd() : "";
  return stack === "" ? `[${head}]` : `${head}\n${stack}`;
}

/**
 * The items of an array, with the holes as `<n empty items>`, up to `iterableLimit`.
 *
 * @param context The state of the call.
 * @param value The array.
 * @param depth The depth of the items.
 * @returns The texts of the items.
 */
function formatArray(context: Context, value: readonly unknown[], depth: number): string[] {
  const output: string[] = [];
  let index = 0;
  while (index < value.length && output.length < context.iterableLimit) {
    if (Object.hasOwn(value, index)) {
      output.push(formatProperty(context, value, depth, String(index), "array"));
      index += 1;
      continue;
    }
    let end = index;
    while (end < value.length && !Object.hasOwn(value, end)) end += 1;
    const empty = end - index;
    output.push(`<${empty} empty item${empty > 1 ? "s" : ""}>`);
    index = end;
  }
  if (index < value.length) output.push(moreItems(value.length - index));
  return output;
}

/**
 * The entries of a set or a map, up to `iterableLimit`.
 *
 * @param context The state of the call.
 * @param value The set or the map.
 * @param depth The depth of the entries.
 * @returns The texts of the entries.
 */
function formatCollection(context: Context, value: Set<unknown> | Map<unknown, unknown>, depth: number): string[] {
  context.indentationLevel += 2;
  const output: string[] = [];
  for (const entry of value instanceof Set ? value : value.entries()) {
    if (output.length === context.iterableLimit) break;
    output.push(
      value instanceof Set
        ? formatValue(context, entry, depth)
        : `${formatValue(context, (entry as [unknown, unknown])[0], depth)} => ${formatValue(context, (entry as [unknown, unknown])[1], depth)}`,
    );
  }
  if (value.size > output.length) output.push(moreItems(value.size - output.length));
  context.indentationLevel -= 2;
  return output;
}

/**
 * The numbers of a typed array, up to `iterableLimit`.
 *
 * @param context The state of the call.
 * @param items The typed array.
 * @returns The texts of the numbers.
 */
function formatTypedArray(context: Context, items: ArrayLike<number | bigint>): string[] {
  const count = Math.min(context.iterableLimit, items.length);
  const output = Array.from({ length: count }, (_, index) => {
    const item = items[index];
    return typeof item === "bigint" ? `${item}n` : formatNumber(Number(item));
  });
  if (items.length > count) output.push(moreItems(items.length - count));
  return output;
}

/**
 * The bytes of a buffer in hex, up to `iterableLimit`.
 *
 * @param context The state of the call.
 * @param buffer The buffer.
 * @returns The text of the bytes.
 */
function formatBufferBytes(context: Context, buffer: ArrayBuffer | SharedArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  const count = Math.min(context.iterableLimit, bytes.length);
  let text = Array.from(bytes.subarray(0, count), (byte) => byte.toString(16).padStart(2, "0")).join(" ");
  const remaining = bytes.length - count;
  if (remaining > 0) text += ` ... ${remaining} more byte${remaining > 1 ? "s" : ""}`;
  return `[Uint8Contents]: <${text}>`;
}

/**
 * The state of a promise: its value, `<pending>`, or `<rejected>` and its reason.
 *
 * @param context The state of the call.
 * @param value The promise.
 * @param depth The depth of its value.
 * @returns The text.
 */
function formatPromise(context: Context, value: Promise<unknown>, depth: number): string {
  const state = promiseState(value);
  if (state.state === "pending") return "<pending>";
  context.indentationLevel += 2;
  const text = formatValue(context, state.value, depth);
  context.indentationLevel -= 2;
  return state.state === "rejected" ? `<rejected> ${text}` : text;
}

/**
 * The text of the count of the items that a value leaves out.
 *
 * @param remaining The count.
 * @returns The text.
 */
function moreItems(remaining: number): string {
  return `... ${remaining} more item${remaining > 1 ? "s" : ""}`;
}

/**
 * The text of one property: its key and its value, or the value alone for an array item.
 *
 * @param context The state of the call.
 * @param value The object.
 * @param depth The depth of the property.
 * @param key The key.
 * @param kind How the entries of the object join.
 * @returns The text.
 */
function formatProperty(context: Context, value: object, depth: number, key: string | symbol, kind: Kind): string {
  const descriptor = Object.getOwnPropertyDescriptor(value, key) ?? {
    value: Reflect.get(value, key),
    enumerable: true,
  };
  let separator = " ";
  let text: string;
  if (descriptor.value !== undefined) {
    const step = context.compact !== true || kind !== "object" ? 2 : 3;
    context.indentationLevel += step;
    text = formatValue(context, descriptor.value, depth);
    if (step === 3 && context.breakLength < text.length) separator = `\n${" ".repeat(context.indentationLevel)}`;
    context.indentationLevel -= step;
  } else if (descriptor.get !== undefined) {
    const label = descriptor.set === undefined ? "Getter" : "Getter/Setter";
    text = context.getters ? formatGetter(context, value, descriptor.get, label, depth) : `[${label}]`;
  } else {
    text = descriptor.set === undefined ? "undefined" : "[Setter]";
  }
  if (kind === "array") return text;

  let name: string;
  if (typeof key === "symbol") name = escapeSequences(key.toString().replace(/['\\]/g, "\\$&"));
  else if (key === "__proto__") name = "['__proto__']";
  else name = /^[A-Za-z_][A-Za-z0-9_]*$/.test(key) ? key : quote(key);
  return `${descriptor.enumerable === false ? `[${name}]` : name}:${separator}${text}`;
}

/**
 * The text of the value of a getter, as `getters: true` shows it.
 *
 * @param context The state of the call.
 * @param value The object of the getter.
 * @param getter The getter.
 * @param label `Getter`, or `Getter/Setter`.
 * @param depth The depth of the value.
 * @returns The text.
 */
function formatGetter(context: Context, value: object, getter: () => unknown, label: string, depth: number): string {
  let result: unknown;
  try {
    result = getter.call(value);
  } catch (error) {
    return `[${label}: <Inspection threw (${error instanceof Error ? error.message : ""})>]`;
  }
  context.indentationLevel += 2;
  let text: string;
  if (result === null) text = `[${label}: null]`;
  else if (typeof result === "object" || typeof result === "function") {
    text = `[${label}] ${formatValue(context, result, depth)}`;
  } else text = `[${label}: ${formatPrimitive(context, result)}]`;
  context.indentationLevel -= 2;
  return text;
}

/**
 * Whether `output` fits on one line from the column `start`.
 *
 * @param context The state of the call.
 * @param output The texts of the entries.
 * @param start The column of the first entry.
 * @param base The text before the entries.
 * @returns Whether it fits.
 */
function isBelowBreakLength(context: Context, output: readonly string[], start: number, base: string): boolean {
  let total = output.length + start;
  if (total + output.length > context.breakLength) return false;
  for (const entry of output) {
    total += entry.length;
    if (total > context.breakLength) return false;
  }
  return base === "" || !base.includes("\n");
}

/**
 * Join the entries of a value on one line when they fit, and else put each one on its own line.
 *
 * @param context The state of the call.
 * @param output The texts of the entries.
 * @param base The text before the braces.
 * @param braces The opening and the closing brace.
 * @param kind How the entries join.
 * @param depth The depth of the entries.
 * @param value The value, whose number items align on the right in columns.
 * @returns The text.
 */
function reduceToSingleString(
  context: Context,
  output: string[],
  base: string,
  braces: [string, string],
  kind: Kind,
  depth: number,
  value: object,
): string {
  const basePart = base === "" ? "" : `${base} `;
  if (context.compact !== true) {
    if (typeof context.compact === "number" && context.compact >= 1) {
      const entries = output.length;
      const lines = kind === "arrayExtras" && entries > 6 ? groupArrayElements(context, output, value) : output;
      if (context.currentDepth - depth < context.compact && entries === lines.length) {
        const start = lines.length + context.indentationLevel + braces[0].length + base.length + 10;
        if (isBelowBreakLength(context, lines, start, base)) {
          const joined = lines.join(", ");
          if (!joined.includes("\n")) return `${basePart}${braces[0]} ${joined} ${braces[1]}`;
        }
      }
      output = lines;
    }
    const indentation = `\n${" ".repeat(context.indentationLevel)}`;
    const trailing = context.trailingComma ? "," : "";
    return `${basePart}${braces[0]}${indentation}  ${output.join(`,${indentation}  `)}${trailing}${indentation}${braces[1]}`;
  }
  if (isBelowBreakLength(context, output, 0, base)) {
    return `${braces[0]}${base === "" ? "" : ` ${base}`} ${output.join(", ")} ${braces[1]}`;
  }
  const indentation = " ".repeat(context.indentationLevel);
  const start = base === "" && braces[0].length === 1 ? " " : `${base === "" ? "" : ` ${base}`}\n${indentation}  `;
  return `${braces[0]}${start}${output.join(`,\n${indentation}  `)} ${braces[1]}`;
}

/**
 * Group the short items of an array into columns, as `Deno.inspect` does for more than six items.
 *
 * @param context The state of the call.
 * @param output The texts of the items.
 * @param value The array. Its items align on the right when each one is a number or a bigint.
 * @returns The lines of the columns, or `output` when the items are too long.
 */
function groupArrayElements(context: Context, output: readonly string[], value: object): string[] {
  let totalLength = 0;
  let maxLength = 0;
  const outputLength = output.length > context.iterableLimit ? output.length - 1 : output.length;
  const separatorSpace = 2;
  const lengths: number[] = [];
  for (const entry of output.slice(0, outputLength)) {
    lengths.push(entry.length);
    totalLength += entry.length + separatorSpace;
    maxLength = Math.max(maxLength, entry.length);
  }
  const actualMax = maxLength + separatorSpace;
  if (actualMax * 3 + context.indentationLevel >= context.breakLength) return [...output];
  if (!(totalLength / actualMax > 5 || maxLength <= 6)) return [...output];

  const averageBias = Math.sqrt(actualMax - totalLength / output.length);
  const biasedMax = Math.max(actualMax - 3 - averageBias, 1);
  const compact = typeof context.compact === "number" ? context.compact : 0;
  const columns = Math.min(
    Math.round(Math.sqrt(2.5 * biasedMax * outputLength) / biasedMax),
    Math.floor((context.breakLength - context.indentationLevel) / actualMax),
    compact * 4,
    15,
  );
  if (columns <= 1) return [...output];

  const maxLineLength: number[] = [];
  for (let column = 0; column < columns; column += 1) {
    let lineLength = 0;
    for (let index = column; index < outputLength; index += columns)
      lineLength = Math.max(lineLength, lengths[index] ?? 0);
    maxLineLength.push(lineLength + separatorSpace);
  }
  const items = ArrayBuffer.isView(value) ? Array.from(value as unknown as ArrayLike<unknown>) : (value as unknown[]);
  const numeric = items.every((item) => typeof item === "number" || typeof item === "bigint");
  const lines: string[] = [];
  for (let start = 0; start < outputLength; start += columns) {
    const end = Math.min(start + columns, outputLength);
    let line = "";
    for (let index = start; index < end - 1; index += 1) {
      const cell = `${output[index]}, `;
      const width = maxLineLength[index - start] ?? 0;
      line += numeric ? cell.padStart(width) : cell.padEnd(width);
    }
    const last = output[end - 1] ?? "";
    line += numeric ? last.padStart((maxLineLength[end - 1 - start] ?? 0) - separatorSpace) : last;
    lines.push(line);
  }
  if (output.length > outputLength) lines.push(output[outputLength] ?? "");
  return lines;
}
