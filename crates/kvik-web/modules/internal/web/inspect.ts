/**
 * The text of a value, as `util.inspect` of Node gives it without colors: the same quotes, layout, line breaks, grouping
 * of short array items into columns, and options. `console`, `node:util`, and `node:assert` use it. The source of the algorithm:
 * https://github.com/denoland/deno/blob/main/ext/web/console/inspect.rs (MIT license, the Deno authors), a port of
 * `util.inspect` of Node.
 */

import { promiseState, textWidth } from "kvik:internal/web/native";

/** The options of `inspect`, with the names and the defaults of `util.inspect` of Node. */
export interface InspectOptions {
  /** Include non-enumerable own properties and symbols. The default is `false`. */
  showHidden?: boolean;
  /**
   * The depth of nested objects that the text shows. A deeper object shows as `[Object]`. The default is 2, and `null` has
   * no limit.
   */
  depth?: number | null;
  /** Style primitives with ANSI escape codes. The default is `false`. */
  colors?: boolean;
  /** Sort the entries of an object, a map, and a set by their text. */
  sorted?: boolean;
  /** Join up to this count of inner levels on one line, or put each entry on its own line with `false`. */
  compact?: number | false;
  /** The most items of an array, a map, or a set. The default is 100. */
  maxArrayLength?: number;
  /** Show the value of each getter. */
  getters?: boolean;
  /** The most characters of a string. The default is 10000. */
  maxStringLength?: number;
  /** The width of a line that a value on one line keeps under. The default is 80. */
  breakLength?: number;
  /** Call the `[Symbol.for("nodejs.util.inspect.custom")]` method of a value. The default is `true`. */
  customInspect?: boolean;
  /** Show Proxy targets and handlers. */
  showProxy?: boolean;
  /** Separate digits of numbers with underscores. */
  numericSeparator?: boolean;
}

/** The state of one call of `inspect`. */
interface Context {
  readonly showHidden: boolean;
  readonly depth: number;
  readonly colors: boolean;
  readonly sorted: boolean;
  readonly compact: number;
  readonly maxArrayLength: number;
  readonly getters: boolean;
  readonly maxStringLength: number;
  readonly breakLength: number;
  readonly customInspect: boolean;
  readonly inspectRef: unknown;
  indentationLevel: number;
  currentDepth: number;
  readonly seen: unknown[];
  readonly circular: Map<unknown, number>;
}

const ANSI_STRIP_RE =
  // biome-ignore lint/suspicious/noControlCharactersInRegex: strips ANSI SGR escapes before measuring display width.
  /\x1b\[[0-?]*[ -/]*[@-~]/g;

/** ANSI SGR open/close pairs used when `colors: true`, matching Node's `util.inspect.styles`. */
const STYLE_CODES: Readonly<Record<string, readonly [number, number]>> = {
  special: [36, 39],
  number: [33, 39],
  bigint: [33, 39],
  boolean: [33, 39],
  undefined: [90, 39],
  null: [1, 22],
  string: [32, 39],
  symbol: [32, 39],
  date: [35, 39],
  regexp: [32, 39],
  module: [4, 24],
};

/** Wrap `text` in ANSI color codes when `colors` is enabled. */
function stylize(colors: boolean, text: string, styleType: string): string {
  if (!colors) return text;
  const pair = STYLE_CODES[styleType];
  return pair === undefined ? text : `\u001b[${pair[0]}m${text}\u001b[${pair[1]}m`;
}

/** The key of the method that tells `inspect` how to show an object: `util.inspect.custom` of Node. */
const CUSTOM_INSPECT = Symbol.for("nodejs.util.inspect.custom");

/** The shortest string that `inspect` can split at its line breaks. */
const MIN_LINE_LENGTH = 16;

/** The type of the primitive in each kind of box, such as `new Number(1)`. */
const BOXED_TYPES: Readonly<Record<string, string>> = {
  number: "Number",
  string: "String",
  boolean: "Boolean",
  bigint: "BigInt",
  symbol: "Symbol",
};

/**
 * The text of `value`, as `util.inspect` of Node gives it.
 *
 * @param value The value.
 * @param options The options of `util.inspect`.
 * @returns The text.
 */
export function inspect(value: unknown, options: InspectOptions = {}, inspectRef?: unknown): string {
  const context: Context = {
    showHidden: options.showHidden ?? false,
    depth: options.depth === null ? Number.POSITIVE_INFINITY : (options.depth ?? 2),
    colors: options.colors ?? false,
    sorted: options.sorted ?? false,
    compact: options.compact === false ? 0 : (options.compact ?? 3),
    maxArrayLength: options.maxArrayLength ?? 100,
    getters: options.getters ?? false,
    maxStringLength: options.maxStringLength ?? 10_000,
    breakLength: options.breakLength ?? 80,
    customInspect: options.customInspect ?? true,
    inspectRef: inspectRef ?? inspect,
    indentationLevel: 0,
    currentDepth: 0,
    seen: [],
    circular: new Map(),
  };
  return formatValue(context, value, 0);
}

/**
 * The text of `value` at the depth `recurseTimes`. An object with a `nodejs.util.inspect.custom` method gets the text
 * that the method returns, or the text of the other value that it returns.
 *
 * @param context The state of the call.
 * @param value The value.
 * @param recurseTimes The depth of the value.
 * @returns The text.
 */
function formatValue(context: Context, value: unknown, recurseTimes: number): string {
  if (value === null) return stylize(context.colors, "null", "null");
  if (typeof value !== "object" && typeof value !== "function") return formatPrimitive(context, value);
  const custom: unknown = Reflect.get(value, CUSTOM_INSPECT);
  const owner: unknown = Reflect.get(value, "constructor");
  if (
    context.customInspect &&
    typeof custom === "function" &&
    custom !== inspect &&
    !(typeof owner === "function" && owner.prototype === value)
  ) {
    const options = {
      showHidden: context.showHidden,
      depth: context.depth,
      colors: context.colors,
      customInspect: context.customInspect,
      showProxy: false,
      maxArrayLength: context.maxArrayLength,
      maxStringLength: context.maxStringLength,
      breakLength: context.breakLength,
      compact: context.compact === 0 ? false : context.compact,
      sorted: context.sorted,
      getters: context.getters,
      stylize: (text: string, styleType?: string) => stylize(context.colors, text, styleType ?? ""),
    };
    const result: unknown = custom.call(value, context.depth - recurseTimes, options, context.inspectRef);
    if (result !== value) {
      if (typeof result !== "string") return formatValue(context, result, recurseTimes);
      return result.replaceAll("\n", `\n${" ".repeat(context.indentationLevel)}`);
    }
  }
  if (context.seen.includes(value)) {
    let index = context.circular.get(value);
    if (index === undefined) {
      index = context.circular.size + 1;
      context.circular.set(value, index);
    }
    return stylize(context.colors, `[Circular *${index}]`, "special");
  }
  return formatRaw(context, value, recurseTimes);
}

/**
 * The text of a value that is no object.
 *
 * @param context The state of the call.
 * @param value The value.
 * @param split Let a long string go on many lines.
 * @returns The text.
 */
function formatPrimitive(context: Context, value: unknown, split = true): string {
  switch (typeof value) {
    case "string":
      return stylize(context.colors, formatString(context, value, split), "string");
    case "number":
      return stylize(context.colors, Object.is(value, -0) ? "-0" : String(value), "number");
    case "bigint":
      return stylize(context.colors, `${value}n`, "bigint");
    case "symbol":
      return stylize(context.colors, formatSymbol(value), "symbol");
    case "boolean":
      return stylize(context.colors, String(value), "boolean");
    case "undefined":
      return stylize(context.colors, "undefined", "undefined");
    default:
      return String(value);
  }
}

/**
 * A quoted string. A string past `maxStringLength` gets cut, and a long string with line breaks gets one part on each
 * line.
 *
 * @param context The state of the call.
 * @param value The string.
 * @param split Let a long string go on many lines.
 * @returns The text.
 */
function formatString(context: Context, value: string, split: boolean): string {
  let text = value;
  let trailer = "";
  if (text.length > context.maxStringLength) {
    const remaining = text.length - context.maxStringLength;
    text = text.slice(0, context.maxStringLength);
    trailer = `... ${remaining} more character${remaining > 1 ? "s" : ""}`;
  }
  if (split && text.length > MIN_LINE_LENGTH && text.length > context.breakLength - context.indentationLevel - 4) {
    const parts = text.split(/(?<=\n)/);
    return parts.map(quote).join(` +\n${" ".repeat(context.indentationLevel + 2)}`) + trailer;
  }
  return quote(text) + trailer;
}

/** The escapes of `util.inspect` for the control characters, by code. */
const ESCAPES: Readonly<Record<number, string>> = { 8: "\\b", 9: "\\t", 10: "\\n", 12: "\\f", 13: "\\r" };

/**
 * `text` in quotes, as `util.inspect` of Node gives it: single quotes, else double quotes for a text with a single quote,
 * else backticks for a text with both.
 *
 * @param text The text.
 * @returns The quoted text.
 */
function quote(text: string): string {
  let mark = "'";
  if (text.includes("'")) {
    if (!text.includes('"')) mark = '"';
    else if (!text.includes("`") && !text.includes("${")) mark = "`";
  }
  return `${mark}${escapeText(text, mark === "'" ? 39 : -1)}${mark}`;
}

/**
 * `text` with the escapes of `util.inspect`: the character of the code `quoteCode`, the backslash, the control
 * characters, and a lone surrogate.
 *
 * @param text The text.
 * @param quoteCode The code of the quote to escape, or -1 for none.
 * @returns The escaped text.
 */
function escapeText(text: string, quoteCode: number): string {
  let result = "";
  for (let index = 0; index < text.length; index++) {
    const code = text.charCodeAt(index);
    if (code === quoteCode || code === 92) {
      result += `\\${text[index]}`;
    } else if (code < 32 || (code > 126 && code < 160)) {
      result += ESCAPES[code] ?? `\\x${code.toString(16).toUpperCase().padStart(2, "0")}`;
    } else if (code >= 0xd8_00 && code <= 0xdf_ff) {
      const next = text.charCodeAt(index + 1);
      if (code <= 0xdb_ff && next >= 0xdc_00 && next <= 0xdf_ff) {
        result += text.slice(index, index + 2);
        index += 1;
      } else {
        result += `\\u${code.toString(16)}`;
      }
    } else {
      result += text[index];
    }
  }
  return result;
}

/**
 * The text of a symbol, as `util.inspect` gives it.
 *
 * @param symbol The symbol.
 * @returns The text.
 */
function formatSymbol(symbol: symbol): string {
  return symbol.toString();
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
function keysOf(value: object, skipIndexes = false, showHidden = false): (string | symbol)[] {
  const rawNames = showHidden ? Object.getOwnPropertyNames(value) : Object.keys(value);
  const names = rawNames.filter((key) => !skipIndexes || !/^(0|[1-9][0-9]*)$/.test(key));
  const rawSymbols = Object.getOwnPropertySymbols(value);
  const symbols = showHidden
    ? rawSymbols
    : rawSymbols.filter((key) => Object.prototype.propertyIsEnumerable.call(value, key));
  return [...names, ...symbols];
}

/** The text of a value before its entries, and the entries that its kind gives. */
interface Shape {
  /** The text before the opening brace. */
  base?: string;
  /** The opening brace, with the prefix. */
  open: string;
  /** The items of an array or a typed array, which close with `]` and go in columns. */
  items?: ArrayLike<unknown>;
  /** The keys of the properties that follow the entries. */
  keys: (string | symbol)[];
  entries?: (depth: number) => string[];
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
  const own = Object.prototype.propertyIsEnumerable.call(value, Symbol.toStringTag);
  const tag = typeof tagValue === "string" && !own ? tagValue : "";
  const shape = shapeOf(context, value, className, tag, recurseTimes);
  if (typeof shape === "string") return shape;

  if (recurseTimes > context.depth) {
    const name = styleOf(value, className, tag).slice(0, -1);
    const label = className === null ? name : `[${name}]`;
    return stylize(context.colors, label, "special");
  }
  const depth = recurseTimes + 1;
  context.seen.push(value);
  context.currentDepth = depth;
  const output = shape.entries?.(depth) ?? [];
  for (const key of shape.keys) output.push(formatProperty(context, value, depth, key, false));
  context.seen.pop();

  const base = shape.base ?? "";
  const reference = context.circular.get(value);
  const marked = reference === undefined ? base : `<ref *${reference}> ${base}`.trimEnd();
  const head = shape.items === undefined ? 0 : output.length - shape.keys.length;
  const lines = context.sorted ? [...output.slice(0, head), ...output.slice(head).sort()] : output;
  return reduceToSingleString(context, lines, marked, shape.open, shape.items, depth);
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
  const isArray = Array.isArray(value);
  if (isArray || (ArrayBuffer.isView(value) && !(value instanceof DataView))) {
    const items = value as ArrayLike<unknown>;
    const plain = isArray && className === "Array" && tag === "";
    const prefix = plain ? "" : prefixOf(className, tag, isArray ? "Array" : "", `(${items.length})`);
    const keys = keysOf(value, true, context.showHidden);
    if (items.length === 0 && keys.length === 0) return `${prefix}[]`;
    return { open: `${prefix}[`, items, keys, entries: (depth) => formatArray(context, items, depth) };
  }
  if (value instanceof Set || value instanceof Map) {
    const prefix = prefixOf(className, tag, value instanceof Set ? "Set" : "Map", `(${value.size})`);
    const keys = keysOf(value, false, context.showHidden);
    if (value.size === 0 && keys.length === 0) return `${prefix}{}`;
    return { open: `${prefix}{`, keys, entries: (depth) => formatCollection(context, value, depth) };
  }

  let keys = keysOf(value, false, context.showHidden);
  if (Object.prototype.toString.call(value) === "[object Arguments]") {
    return keys.length === 0 ? "[Arguments] {}" : { open: "[Arguments] {", keys };
  }
  if (className === "Object") {
    const open = tag === "" ? "{" : `${prefixOf(className, tag, "Object")}{`;
    return keys.length === 0 ? `${open}}` : { open, keys };
  }
  let base = "";
  let open = "{";
  if (typeof value === "function") {
    base = stylize(context.colors, functionBase(value, className, tag), "special");
    if (keys.length === 0) return base;
  } else if (value instanceof RegExp) {
    base = stylize(context.colors, withPrefix(String(value), className, tag, "RegExp"), "regexp");
    if (keys.length === 0 || recurseTimes > context.depth) return base;
  } else if (value instanceof Date) {
    base = stylize(
      context.colors,
      withPrefix(Number.isNaN(value.getTime()) ? "Invalid Date" : value.toISOString(), className, tag, "Date"),
      "date",
    );
    if (keys.length === 0) return base;
  } else if (value instanceof Error) {
    base = errorBase(context, value, className);
    const text = base;
    keys = keys.filter((key) => {
      const own: unknown = Reflect.get(value, key);
      return !(["name", "message", "stack"].includes(String(key)) && (typeof own !== "string" || text.includes(own)));
    });
    if (Object.hasOwn(value, "cause") && !keys.includes("cause")) keys.push("cause");
    if (Array.isArray(Reflect.get(value, "errors")) && !keys.includes("errors")) keys.push("errors");
    if (keys.length === 0) return base;
  } else if (value instanceof ArrayBuffer || value instanceof SharedArrayBuffer) {
    const prefix = prefixOf(className, tag, value instanceof ArrayBuffer ? "ArrayBuffer" : "SharedArrayBuffer");
    return { open: `${prefix}{`, keys: ["byteLength", ...keys], entries: () => [formatBufferBytes(context, value)] };
  } else if (value instanceof DataView) {
    open = `${prefixOf(className, tag, "DataView")}{`;
    keys = ["byteLength", "byteOffset", "buffer", ...keys];
  } else if (value instanceof Promise) {
    return {
      open: `${prefixOf(className, tag, "Promise")}{`,
      keys,
      entries: (depth) => [formatPromise(context, value, depth)],
    };
  } else if (value instanceof WeakSet || value instanceof WeakMap) {
    const prefix = prefixOf(className, tag, value instanceof WeakSet ? "WeakSet" : "WeakMap");
    return { open: `${prefix}{`, keys, entries: () => ["<items unknown>"] };
  } else if (isBoxed(value)) {
    const primitive: unknown = value.valueOf();
    if (typeof primitive === "string") keys = keys.slice(primitive.length);
    const type = BOXED_TYPES[typeof primitive];
    const owner = type === className ? "" : className === null ? " (null prototype)" : ` (${className})`;
    base = `[${type}${owner}: ${formatPrimitive(context, primitive, false)}]`;
    if (tag !== "" && tag !== className) base += ` [${tag}]`;
    if (keys.length === 0) return base;
  } else {
    const style = styleOf(value, className, tag);
    if (keys.length === 0) return `${style}{}`;
    open = `${style}{`;
  }
  return { base, open, keys };
}

/**
 * `text` of a value of the type `type`, with the prefix of its constructor and its tag when they are not the usual ones.
 *
 * @param text The text.
 * @param className The name of its constructor, or `null`.
 * @param tag Its tag, or `""`.
 * @param type The type, such as `Date`.
 * @returns The text with its prefix.
 */
function withPrefix(text: string, className: string | null, tag: string, type: string): string {
  const prefix = prefixOf(className, tag, type);
  return prefix === `${type} ` ? text : `${prefix}${text}`;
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
function isBoxed(value: object): boolean {
  return (
    value instanceof Number ||
    value instanceof String ||
    value instanceof Boolean ||
    value instanceof BigInt ||
    value instanceof Symbol
  );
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
function errorBase(context: Context, error: Error, className: string | null): string {
  const name = error.name == null ? "Error" : String(error.name);
  const message = error.message == null ? "" : String(error.message);
  const head = name === "" ? message : message === "" ? name : `${name}: ${message}`;
  const stack = typeof error.stack === "string" ? error.stack.trimEnd() : "";
  let text = stack === "" ? head : /^\s+at /.test(stack) ? `${head}\n${stack}` : stack;
  text = withClassName(text, className, name);
  if (!text.includes("\n    at")) text = `[${text}]`;
  return context.indentationLevel === 0 ? text : text.replaceAll("\n", `\n${" ".repeat(context.indentationLevel)}`);
}

/**
 * `text`, the text of an error whose name is `name`, with the name of its class first, as `improveStack` of Node does:
 * `ConfigError: …` for a class whose name holds the name, and `E [Error]: …` for another.
 *
 * @param text The text of the error.
 * @param className The name of the class of the error.
 * @param name The name of the error.
 * @returns The text.
 */
function withClassName(text: string, className: string | null, name: string): string {
  if (className === null || className === name || !name.endsWith("Error") || !text.startsWith(name)) return text;
  const next = text[name.length];
  if (next !== undefined && next !== ":" && next !== "\n") return text;
  const rest = text.slice(name.length);
  return className.includes(name) ? `${className}${rest}` : `${className} [${name}]${rest}`;
}

/**
 * The items of an array or a typed array, with the holes as `<n empty items>`, up to `maxArrayLength`.
 *
 * @param context The state of the call.
 * @param value The array.
 * @param depth The depth of the items.
 * @returns The texts of the items.
 */
function formatArray(context: Context, value: ArrayLike<unknown>, depth: number): string[] {
  const output: string[] = [];
  let index = 0;
  while (index < value.length && output.length < context.maxArrayLength) {
    if (Object.hasOwn(value, index)) {
      output.push(formatProperty(context, value, depth, String(index), true));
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
 * The entries of a set or a map, up to `maxArrayLength`.
 *
 * @param context The state of the call.
 * @param value The set or the map.
 * @param depth The depth of the entries.
 * @returns The texts of the entries.
 */
function formatCollection(context: Context, value: Set<unknown> | Map<unknown, unknown>, depth: number): string[] {
  context.indentationLevel += 2;
  const output: string[] = [];
  for (const [key, item] of value.entries()) {
    if (output.length === context.maxArrayLength) break;
    output.push(
      value instanceof Map
        ? `${formatValue(context, key, depth)} => ${formatValue(context, item, depth)}`
        : formatValue(context, key, depth),
    );
  }
  if (value.size > output.length) output.push(moreItems(value.size - output.length));
  context.indentationLevel -= 2;
  return output;
}

/**
 * The bytes of a buffer in hex, up to `maxArrayLength`.
 *
 * @param context The state of the call.
 * @param buffer The buffer.
 * @returns The text of the bytes.
 */
function formatBufferBytes(context: Context, buffer: ArrayBuffer | SharedArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  const count = Math.min(context.maxArrayLength, bytes.length);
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
 * @param item Whether it is an item of an array, which shows without its key.
 * @returns The text.
 */
function formatProperty(context: Context, value: object, depth: number, key: string | symbol, item: boolean): string {
  const descriptor = Object.getOwnPropertyDescriptor(value, key) ?? {
    value: Reflect.get(value, key),
    enumerable: false,
  };
  let text: string;
  if ("value" in descriptor) {
    context.indentationLevel += 2;
    text = formatValue(context, descriptor.value, depth);
    context.indentationLevel -= 2;
  } else if (descriptor.get !== undefined) {
    const label = descriptor.set === undefined ? "Getter" : "Getter/Setter";
    text = context.getters
      ? formatGetter(context, value, descriptor.get, label, depth)
      : stylize(context.colors, `[${label}]`, "special");
  } else {
    text =
      descriptor.set === undefined
        ? stylize(context.colors, "undefined", "undefined")
        : stylize(context.colors, "[Setter]", "special");
  }
  if (item) return text;

  let name: string;
  if (typeof key === "symbol") name = escapeText(key.toString(), 39);
  else if (key === "__proto__") name = "['__proto__']";
  else name = /^[A-Za-z_][A-Za-z0-9_]*$/.test(key) ? key : quote(key);
  return `${descriptor.enumerable === false ? `[${name}]` : name}: ${text}`;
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
    total += context.colors ? entry.replace(ANSI_STRIP_RE, "").length : entry.length;
    if (total > context.breakLength) return false;
  }
  return !base.includes("\n");
}

/**
 * Join the entries of a value on one line when they fit, and else put each one on its own line.
 *
 * @param context The state of the call.
 * @param output The texts of the entries.
 * @param base The text before the opening brace.
 * @param open The opening brace, with its prefix.
 * @param items The items of an array, whose long list goes in columns.
 * @param depth The depth of the entries.
 * @returns The text.
 */
function reduceToSingleString(
  context: Context,
  output: string[],
  base: string,
  open: string,
  items: ArrayLike<unknown> | undefined,
  depth: number,
): string {
  const close = items === undefined ? "}" : "]";
  const basePart = base === "" ? "" : `${base} `;
  let lines = output;
  if (context.compact >= 1) {
    if (items !== undefined && output.length > 6) lines = groupArrayElements(context, output, items);
    if (context.currentDepth - depth < context.compact && output.length === lines.length) {
      const start = lines.length + context.indentationLevel + open.length + base.length + 10;
      if (isBelowBreakLength(context, lines, start, base)) {
        const joined = lines.join(", ");
        if (!joined.includes("\n")) return `${basePart}${open} ${joined} ${close}`;
      }
    }
  }
  const indentation = `\n${" ".repeat(context.indentationLevel)}`;
  return `${basePart}${open}${indentation}  ${lines.join(`,${indentation}  `)}${indentation}${close}`;
}

/**
 * Group the short items of an array into columns, as `util.inspect` does for more than six items.
 *
 * @param context The state of the call.
 * @param output The texts of the items.
 * @param items The items. They align on the right when each one is a number or a bigint.
 * @returns The lines of the columns, or `output` when the items are too long.
 */
function groupArrayElements(context: Context, output: string[], items: ArrayLike<unknown>): string[] {
  const separatorSpace = 2;
  const count = output.length > context.maxArrayLength ? output.length - 1 : output.length;
  const entries = output.slice(0, count);
  const lengths = entries.map(displayWidth);
  const totalLength = lengths.reduce((total, length) => total + length + separatorSpace, 0);
  const maxLength = lengths.reduce((most, length) => Math.max(most, length), 0);
  const actualMax = maxLength + separatorSpace;
  if (actualMax * 3 + context.indentationLevel >= context.breakLength) return output;
  if (totalLength / actualMax <= 5 && maxLength > 6) return output;

  const averageBias = Math.sqrt(actualMax - totalLength / output.length);
  const biasedMax = Math.max(actualMax - 3 - averageBias, 1);
  const columns = Math.min(
    Math.round(Math.sqrt(2.5 * biasedMax * count) / biasedMax),
    Math.floor((context.breakLength - context.indentationLevel) / actualMax),
    context.compact * 4,
    15,
  );
  if (columns <= 1) return output;

  const rows: string[][] = [];
  for (let start = 0; start < count; start += columns) rows.push(entries.slice(start, start + columns));
  const widths = Array.from(
    { length: columns },
    (_, column) =>
      rows.reduce((most, row) => Math.max(most, row[column] === undefined ? 0 : displayWidth(row[column])), 0) +
      separatorSpace,
  );
  const numeric = Array.prototype.every.call(items, (item) => typeof item === "number" || typeof item === "bigint");
  const lines = rows.map((row) =>
    row
      .map((entry, column) => {
        const width = (widths[column] ?? 0) + entry.length - displayWidth(entry);
        if (column < row.length - 1) return numeric ? `${entry}, `.padStart(width) : `${entry}, `.padEnd(width);
        return numeric ? entry.padStart(width - separatorSpace) : entry;
      })
      .join(""),
  );
  if (output.length > count) lines.push(output[count] ?? "");
  return lines;
}

/**
 * The columns that `text` takes in a terminal, as `getStringWidth` of Node counts them: each code point of the NFC form.
 *
 * @param text The text.
 * @returns The columns.
 */
export function displayWidth(text: string): number {
  const plain = text.includes("\u001b") ? text.replace(ANSI_STRIP_RE, "") : text;
  return /^[\x20-\x7e]*$/.test(plain) ? plain.length : textWidth(plain.normalize("NFC"));
}
