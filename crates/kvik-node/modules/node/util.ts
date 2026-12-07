/**
 * The code of `node:util`: `format`, `formatWithOptions`, `inspect`, `promisify`, `callbackify`, `types`,
 * `isDeepStrictEqual`, `styleText`, `stripVTControlCharacters`, `parseArgs`, `debuglog`, `deprecate`, `inherits`,
 * `toUSVString`, `TextEncoder`, and `TextDecoder`. Its declaration is `types/util.d.ts`.
 */

import { nextTick } from "kvik:internal/native";
import { isDeepStrictEqual } from "kvik:internal/node/deep_equal";
import { invalidArgType, invalidArgValue } from "kvik:internal/node/errors";
import { isProxy as nativeIsProxy } from "kvik:internal/node/native";
import { parseArgs } from "kvik:internal/node/parse_args";
import { TextDecoder, TextEncoder } from "kvik:internal/web/encoding";
import { formatWithOptions as rawFormatWithOptions } from "kvik:internal/web/format";
import { type InspectOptions, inspect as rawInspect } from "kvik:internal/web/inspect";
import { promiseState } from "kvik:internal/web/native";
import type * as Declared from "node:util";

/** The `process` global when installed by `kvik-process`. */
interface MaybeProcess {
  env?: Record<string, string | undefined>;
  pid?: number;
  stdout?: { isTTY?: boolean; hasColors?: () => boolean; write?: (chunk: unknown) => unknown };
  stderr?: { write?: (chunk: string) => unknown };
  emitWarning?: (message: string, type?: string, code?: string) => void;
}

function maybeProcess(): MaybeProcess | undefined {
  return (globalThis as { process?: MaybeProcess }).process;
}

/** Snapshot of `NODE_DEBUG` read once at module initialization, matching Node's `util.debuglog`. */
const INITIAL_NODE_DEBUG = maybeProcess()?.env?.NODE_DEBUG ?? "";

/** ANSI SGR open/close pairs matching Node's `util.inspect.colors`. */
const inspectColors: Record<string, [number, number]> = {
  reset: [0, 0],
  bold: [1, 22],
  dim: [2, 22],
  italic: [3, 23],
  underline: [4, 24],
  blink: [5, 25],
  inverse: [7, 27],
  hidden: [8, 28],
  strikethrough: [9, 29],
  doubleunderline: [21, 24],
  black: [30, 39],
  red: [31, 39],
  green: [32, 39],
  yellow: [33, 39],
  blue: [34, 39],
  magenta: [35, 39],
  cyan: [36, 39],
  white: [37, 39],
  bgBlack: [40, 49],
  bgRed: [41, 49],
  bgGreen: [42, 49],
  bgYellow: [43, 49],
  bgBlue: [44, 49],
  bgMagenta: [45, 49],
  bgCyan: [46, 49],
  bgWhite: [47, 49],
  framed: [51, 54],
  overlined: [53, 55],
  gray: [90, 39],
  redBright: [91, 39],
  greenBright: [92, 39],
  yellowBright: [93, 39],
  blueBright: [94, 39],
  magentaBright: [95, 39],
  cyanBright: [96, 39],
  whiteBright: [97, 39],
  bgGray: [100, 49],
  bgRedBright: [101, 49],
  bgGreenBright: [102, 49],
  bgYellowBright: [103, 49],
  bgBlueBright: [104, 49],
  bgMagentaBright: [105, 49],
  bgCyanBright: [106, 49],
  bgWhiteBright: [107, 49],
};

/** Alias names accepted by `styleText` in addition to `inspect.colors`. */
const STYLE_ALIASES: Readonly<Record<string, readonly [number, number] | null>> = {
  ...inspectColors,
  none: null,
  grey: [90, 39],
  blackBright: [90, 39],
  bgGrey: [100, 49],
  bgBlackBright: [100, 49],
  faint: [2, 22],
  crossedout: [9, 29],
  strikeThrough: [9, 29],
  crossedOut: [9, 29],
  conceal: [8, 28],
  swapColors: [7, 27],
  swapcolors: [7, 27],
  doubleUnderline: [21, 24],
};

const inspectStyles: Record<string, string> = {
  special: "cyan",
  number: "yellow",
  bigint: "yellow",
  boolean: "yellow",
  undefined: "grey",
  null: "bold",
  string: "green",
  symbol: "green",
  date: "magenta",
  module: "underline",
};

const inspectCustom = Symbol.for("nodejs.util.inspect.custom");

/** Inspect `value` as Node's `util.inspect`, accepting either an options object or `(showHidden, depth, colors)`. */
function inspectFn(
  value: unknown,
  showHiddenOrOptions?: boolean | InspectOptions | null,
  depth?: number | null,
  colors?: boolean,
): string {
  const defaults = inspect.defaultOptions;
  let options: InspectOptions;
  if (typeof showHiddenOrOptions === "object" && showHiddenOrOptions !== null) {
    options = { ...defaults, ...showHiddenOrOptions };
  } else {
    options = {
      ...defaults,
      ...(typeof showHiddenOrOptions === "boolean" ? { showHidden: showHiddenOrOptions } : {}),
      ...(depth !== undefined ? { depth } : {}),
      ...(colors !== undefined ? { colors } : {}),
    };
  }
  return rawInspect(value, options, inspect);
}

export const inspect: typeof Declared.inspect = Object.assign(inspectFn, {
  custom: inspectCustom,
  defaultOptions: {
    showHidden: false,
    depth: 2,
    colors: false,
    customInspect: true,
    showProxy: false,
    maxArrayLength: 100,
    maxStringLength: 10_000,
    breakLength: 80,
    compact: 3,
    sorted: false,
    getters: false,
    numericSeparator: false,
  } as Required<InspectOptions>,
  colors: inspectColors,
  styles: inspectStyles,
});

/** Validate `inspectOptions` and format arguments with `formatWithOptions`, honoring `util.inspect.defaultOptions`. */
export function formatWithOptions(inspectOptions: InspectOptions, ...args: unknown[]): string {
  if (typeof inspectOptions !== "object" || inspectOptions === null) {
    throw invalidArgType("inspectOptions", "Object", inspectOptions);
  }
  return rawFormatWithOptions({ ...inspect.defaultOptions, ...inspectOptions }, ...args);
}

/** Format arguments using `util.inspect.defaultOptions`. */
export function format(...args: unknown[]): string {
  return rawFormatWithOptions({ ...inspect.defaultOptions }, ...args);
}

export { isDeepStrictEqual, parseArgs, TextDecoder, TextEncoder };

const promisifyCustom = Symbol.for("nodejs.util.promisify.custom");

/** Convert a callback-last function into one returning a `Promise`, respecting `[util.promisify.custom]`. */
function promisifyFn<T extends (...args: never[]) => unknown>(original: T): (...args: unknown[]) => Promise<unknown> {
  if (typeof original !== "function") throw invalidArgType("original", "of type function", original);
  const custom = (original as unknown as Record<symbol, unknown>)[promisifyCustom];
  if (custom !== undefined) {
    if (typeof custom !== "function") throw invalidArgType("util.promisify.custom", "of type function", custom);
    return Object.defineProperty(custom, promisifyCustom, {
      value: custom,
      enumerable: false,
      writable: false,
      configurable: true,
    }) as (...args: unknown[]) => Promise<unknown>;
  }
  function fn(this: unknown, ...args: unknown[]): Promise<unknown> {
    return new Promise((resolve, reject) => {
      try {
        Reflect.apply(original, this, [
          ...args,
          (error: unknown, value: unknown) => {
            if (error) reject(error);
            else resolve(value);
          },
        ]);
      } catch (error) {
        reject(error);
      }
    });
  }
  Object.setPrototypeOf(fn, Object.getPrototypeOf(original));
  Object.defineProperty(fn, promisifyCustom, { value: fn, enumerable: false, writable: false, configurable: true });
  return Object.defineProperties(fn, Object.getOwnPropertyDescriptors(original));
}

export const promisify: typeof Declared.promisify = Object.assign(promisifyFn, { custom: promisifyCustom });

/** Convert an async / promise-returning function into a Node-style error-first callback function. */
export function callbackify<T extends (...args: never[]) => Promise<unknown>>(
  original: T,
): (...args: unknown[]) => void {
  if (typeof original !== "function") throw invalidArgType("original", "of type function", original);
  function callbackified(this: unknown, ...args: unknown[]): void {
    const callback = args.pop();
    if (typeof callback !== "function") {
      throw invalidArgType("The last", "of type function", callback);
    }
    Reflect.apply(original, this, args).then(
      (result: unknown) => {
        nextTick(() => {
          Reflect.apply(callback as (err: null, value: unknown) => void, this, [null, result]);
        });
      },
      (reason: unknown) => {
        let error = reason;
        if (!error) {
          error = Object.assign(new Error("Promise was rejected with a falsy value"), {
            code: "ERR_FALSY_VALUE_REJECTION",
            reason,
          });
        }
        nextTick(() => {
          Reflect.apply(callback as (err: unknown) => void, this, [error]);
        });
      },
    );
  }
  Object.setPrototypeOf(callbackified, Object.getPrototypeOf(original));
  const descriptors: PropertyDescriptorMap = Object.getOwnPropertyDescriptors(original);
  descriptors.name = { value: `${original.name}Callbackified`, writable: false, enumerable: false, configurable: true };
  descriptors.length = { value: original.length + 1, writable: false, enumerable: false, configurable: true };
  return Object.defineProperties(callbackified, descriptors);
}

/** Values of `FORCE_COLOR` that enable ANSI color output in Node. */
const FORCE_COLOR_TRUTHY = new Set(["", "1", "2", "3", "true"]);

/** Whether ANSI styling should be emitted when `validateStream` is `true`, matching Node's `styleText`. */
function shouldStyle(stream?: { isTTY?: boolean; hasColors?: () => boolean; write?: unknown }): boolean {
  const proc = maybeProcess();
  const env = proc?.env;
  if (env?.FORCE_COLOR !== undefined) {
    return FORCE_COLOR_TRUTHY.has(env.FORCE_COLOR);
  }
  if (
    (env?.NO_COLOR !== undefined && env.NO_COLOR !== "") ||
    (env?.NODE_DISABLE_COLORS !== undefined && env.NODE_DISABLE_COLORS !== "")
  ) {
    return false;
  }
  const target = stream ?? proc?.stdout;
  if (typeof target?.hasColors === "function") return Boolean(target.hasColors());
  return Boolean(target?.isTTY) && env?.TERM !== "dumb";
}

/** Format `text` with one or more ANSI style names, matching Node's `util.styleText`. */
export function styleText(
  formatSpec: string | readonly string[],
  text: string,
  options?: Declared.StyleTextOptions,
): string {
  if (typeof text !== "string") throw invalidArgType("text", "of type string", text);
  if (options !== undefined && (typeof options !== "object" || options === null)) {
    throw invalidArgType("options", "of type object", options);
  }
  const validateStream = options?.validateStream ?? true;
  if (typeof validateStream !== "boolean") {
    throw invalidArgType("options.validateStream", "of type boolean", validateStream);
  }
  const stream = options?.stream as { isTTY?: boolean; hasColors?: () => boolean; write?: unknown } | undefined;
  if (stream !== undefined) {
    if (typeof stream !== "object" || stream === null || typeof stream.write !== "function") {
      throw invalidArgType("options.stream", "an instance of Stream", stream);
    }
  }
  const formats = Array.isArray(formatSpec) ? formatSpec : [formatSpec];
  const pairs: (readonly [number, number])[] = [];
  for (const item of formats) {
    if (typeof item !== "string") throw invalidArgType("format", "of type string", item);
    if (!Object.hasOwn(STYLE_ALIASES, item)) {
      throw invalidArgValue(
        "format",
        item,
        `must be one of: ${Object.keys(STYLE_ALIASES)
          .map((key) => `'${key}'`)
          .join(", ")}`,
      );
    }
    const pair = STYLE_ALIASES[item];
    if (pair !== null && pair !== undefined) pairs.push(pair);
  }
  if (pairs.length === 0 || (validateStream && !shouldStyle(stream))) return text;
  let prefix = "";
  let suffix = "";
  let body = text;
  for (let i = 0; i < pairs.length; i++) {
    const [open, close] = pairs[i] as readonly [number, number];
    const openSeq = `\u001b[${open}m`;
    const closeSeq = `\u001b[${close}m`;
    const replacement = close === 22 ? `${closeSeq}${openSeq}` : openSeq;
    body = body.replaceAll(closeSeq, replacement);
    prefix += openSeq;
    suffix = closeSeq + suffix;
  }
  return `${prefix}${body}${suffix}`;
}

const VT_CONTROL_RE =
  // biome-ignore lint/suspicious/noControlCharactersInRegex: strips ANSI/VT escape sequences as Node does.
  /\x1b(?:\][^\x07\x1b\x9c]*(?:\x07|\x1b\\|\x9c)|\[[0-?]*[ -/]*[@-~]|[PX^_][^\x1b\x9c]*(?:\x1b\\|\x9c)|[ -/]+[\x30-\x7e]|[\x30-\x7e])|\x9b[0-?]*[ -/]*[@-~]/g;

/** Remove VT/ANSI escape sequences from `str`. */
export function stripVTControlCharacters(str: string): string {
  if (typeof str !== "string") throw invalidArgType("str", "of type string", str);
  return str.replace(VT_CONTROL_RE, "");
}

/** Test whether `section` matches any comma-separated pattern in the startup `NODE_DEBUG` snapshot. */
function isDebugEnabled(section: string): boolean {
  if (!INITIAL_NODE_DEBUG) return false;
  const upper = section.toUpperCase();
  for (const token of INITIAL_NODE_DEBUG.split(",")) {
    const trimmed = token.trim().toUpperCase();
    if (trimmed === "") continue;
    const escaped = trimmed.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replaceAll("*", ".*");
    if (new RegExp(`^${escaped}$`).test(upper)) return true;
  }
  return false;
}

/** Return a conditional debug logger controlled by `NODE_DEBUG`, matching Node's `util.debuglog`. */
export function debuglog(section: string, callback?: (fn: Declared.DebugLoggerFunction) => void): Declared.DebugLogger {
  const name = String(section).toUpperCase();
  const enabled = isDebugEnabled(name);
  let initialized = false;
  let activeFn: Declared.DebugLoggerFunction = () => {};
  const logger = ((...args: unknown[]) => {
    if (!initialized) {
      initialized = true;
      if (enabled) {
        activeFn = (...inner: unknown[]) => {
          const proc = maybeProcess();
          const line = `${name} ${proc?.pid ?? 0}: ${format(...inner)}\n`;
          if (typeof proc?.stderr?.write === "function") proc.stderr.write(line);
          else console.error(line.trimEnd());
        };
      }
      if (typeof callback === "function") callback(activeFn);
    }
    activeFn(...args);
  }) as Declared.DebugLogger;
  Object.defineProperty(logger, "enabled", {
    enumerable: true,
    configurable: true,
    get: () => enabled,
  });
  return logger;
}

export const debug = debuglog;

/** Deprecation codes already warned about globally, matching Node's once-per-code deduplication. */
const warnedCodes = new Set<string>();

/** Wrap `fn` to emit a one-time `DeprecationWarning` on first invocation (supporting both call and `new`). */
export function deprecate<T extends (...args: never[]) => unknown>(fn: T, message: string, code?: string): T {
  if (typeof fn !== "function") throw invalidArgType("fn", "of type function", fn);
  if (code !== undefined && typeof code !== "string") throw invalidArgType("code", "of type string", code);
  let warned = false;
  function deprecated(this: unknown, ...args: unknown[]): unknown {
    const shouldWarn = code !== undefined ? !warnedCodes.has(code) : !warned;
    if (shouldWarn) {
      warned = true;
      if (code !== undefined) warnedCodes.add(code);
      const proc = maybeProcess();
      if (typeof proc?.emitWarning === "function") proc.emitWarning(message, "DeprecationWarning", code);
      else console.warn(`DeprecationWarning${code ? ` [${code}]` : ""}: ${message}`);
    }
    if (new.target) return Reflect.construct(fn, args, new.target);
    return Reflect.apply(fn, this, args);
  }
  Object.setPrototypeOf(deprecated, fn);
  if (fn.prototype) deprecated.prototype = fn.prototype;
  return deprecated as unknown as T;
}

/** Legacy prototype inheritance helper `util.inherits(ctor, superCtor)`. */
export function inherits(ctor: unknown, superCtor: unknown): void {
  if (ctor === undefined || ctor === null) throw invalidArgType("ctor", "of type function", ctor);
  if (superCtor === undefined || superCtor === null) throw invalidArgType("superCtor", "of type function", superCtor);
  const superProto = (superCtor as { prototype?: object }).prototype;
  if (superProto === undefined) throw invalidArgType("superCtor.prototype", "of type object", superProto);
  Object.defineProperty(ctor, "super_", { value: superCtor, writable: true, configurable: true });
  Object.setPrototypeOf((ctor as { prototype: object }).prototype, superProto);
}

/** Replace lone surrogates in `input` with U+FFFD, matching `util.toUSVString` (throws on Symbol). */
export function toUSVString(input: string): string {
  return `${input}`.toWellFormed();
}

/** Brand-checking helpers for `util.types` and `node:util/types`. */
const typedArrayTag = Object.getOwnPropertyDescriptor(
  Object.getPrototypeOf(Uint8Array.prototype),
  Symbol.toStringTag,
)?.get;
const dateTime = Date.prototype.getTime;
const regExpDotAll = Object.getOwnPropertyDescriptor(RegExp.prototype, "dotAll")?.get;
const mapSize = Object.getOwnPropertyDescriptor(Map.prototype, "size")?.get;
const setSize = Object.getOwnPropertyDescriptor(Set.prototype, "size")?.get;
const weakMapHas = WeakMap.prototype.has;
const weakSetHas = WeakSet.prototype.has;
const arrayBufferByteLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, "byteLength")?.get;
const sharedArrayBufferByteLength =
  typeof SharedArrayBuffer === "function"
    ? Object.getOwnPropertyDescriptor(SharedArrayBuffer.prototype, "byteLength")?.get
    : undefined;
const dataViewBuffer = Object.getOwnPropertyDescriptor(DataView.prototype, "buffer")?.get;
const mapIterProto = Object.getPrototypeOf(new Map()[Symbol.iterator]());
const setIterProto = Object.getPrototypeOf(new Set()[Symbol.iterator]());
const asyncFnProto = Object.getPrototypeOf(async () => {});
const genFnProto = Object.getPrototypeOf(function* () {});
const asyncGenFnProto = Object.getPrototypeOf(async function* () {});
const genObjProto = Object.getPrototypeOf(Object.getPrototypeOf((function* () {})()));
const asyncGenObjProto = Object.getPrototypeOf(Object.getPrototypeOf((async function* () {})()));

function brand(value: unknown, check: (() => unknown) | undefined): boolean {
  if (typeof value !== "object" || value === null || check === undefined) return false;
  try {
    check.call(value);
    return true;
  } catch {
    return false;
  }
}

function typedTag(value: unknown): string | undefined {
  if (!ArrayBuffer.isView(value)) return undefined;
  try {
    const tag = typedArrayTag?.call(value);
    return typeof tag === "string" ? tag : undefined;
  } catch {
    return undefined;
  }
}

function isBoxed(value: unknown, check: () => unknown): boolean {
  if (typeof value !== "object" || value === null) return false;
  try {
    check.call(value);
    return true;
  } catch {
    return false;
  }
}

function isWeak(value: unknown, check: (this: unknown, key: object) => boolean): boolean {
  if (typeof value !== "object" || value === null) return false;
  try {
    check.call(value, value);
    return true;
  } catch {
    return false;
  }
}

function isArrayBuffer(value: unknown): value is ArrayBuffer {
  return brand(value, arrayBufferByteLength);
}

function isSharedArrayBuffer(value: unknown): value is SharedArrayBuffer {
  return brand(value, sharedArrayBufferByteLength);
}

// biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
function isBooleanObject(value: unknown): value is Boolean {
  return isBoxed(value, Boolean.prototype.valueOf);
}

// biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
function isNumberObject(value: unknown): value is Number {
  return isBoxed(value, Number.prototype.valueOf);
}

// biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
function isStringObject(value: unknown): value is String {
  return isBoxed(value, String.prototype.valueOf);
}

// biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
function isSymbolObject(value: unknown): value is Symbol {
  return isBoxed(value, Symbol.prototype.valueOf);
}

// biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
function isBigIntObject(value: unknown): value is BigInt {
  return isBoxed(value, BigInt.prototype.valueOf);
}

/** Check whether `value` has an own or inherited `Symbol.toStringTag` property descriptor (without invoking getters). */
function hasToStringTag(value: object): boolean {
  for (let current: object | null = value; current !== null; current = Object.getPrototypeOf(current)) {
    if (Object.getOwnPropertyDescriptor(current, Symbol.toStringTag) !== undefined) return true;
  }
  return false;
}

export const types: typeof Declared.types = {
  isAnyArrayBuffer: (value: unknown): value is ArrayBufferLike => isArrayBuffer(value) || isSharedArrayBuffer(value),
  isArgumentsObject: (value: unknown): boolean => {
    if (typeof value !== "object" || value === null || hasToStringTag(value)) return false;
    return Object.prototype.toString.call(value) === "[object Arguments]";
  },
  isArrayBuffer,
  isArrayBufferView: (value: unknown): value is ArrayBufferView => ArrayBuffer.isView(value),
  isAsyncFunction: (value: unknown): boolean => {
    if (typeof value !== "function") return false;
    const proto = Object.getPrototypeOf(value);
    return proto === asyncFnProto || proto === asyncGenFnProto;
  },
  isBigInt64Array: (value: unknown): value is BigInt64Array => typedTag(value) === "BigInt64Array",
  isBigIntObject,
  isBigUint64Array: (value: unknown): value is BigUint64Array => typedTag(value) === "BigUint64Array",
  isBooleanObject,
  isBoxedPrimitive: (value: unknown): boolean =>
    isBooleanObject(value) ||
    isNumberObject(value) ||
    isStringObject(value) ||
    isSymbolObject(value) ||
    isBigIntObject(value),
  isCryptoKey: (_value: unknown): boolean => false,
  isDataView: (value: unknown): value is DataView => brand(value, dataViewBuffer),
  isDate: (value: unknown): value is Date => brand(value, dateTime),
  isExternal: (_value: unknown): boolean => false,
  isFloat16Array: (value: unknown): boolean => typedTag(value) === "Float16Array",
  isFloat32Array: (value: unknown): value is Float32Array => typedTag(value) === "Float32Array",
  isFloat64Array: (value: unknown): value is Float64Array => typedTag(value) === "Float64Array",
  isGeneratorFunction: (value: unknown): boolean => {
    if (typeof value !== "function") return false;
    const proto = Object.getPrototypeOf(value);
    return proto === genFnProto || proto === asyncGenFnProto;
  },
  isGeneratorObject: (value: unknown): boolean => {
    if (typeof value !== "object" || value === null) return false;
    const proto = Object.getPrototypeOf(value);
    if (proto === null) return false;
    const superProto = Object.getPrototypeOf(proto);
    return superProto === genObjProto || superProto === asyncGenObjProto;
  },
  isInt8Array: (value: unknown): value is Int8Array => typedTag(value) === "Int8Array",
  isInt16Array: (value: unknown): value is Int16Array => typedTag(value) === "Int16Array",
  isInt32Array: (value: unknown): value is Int32Array => typedTag(value) === "Int32Array",
  isKeyObject: (_value: unknown): boolean => false,
  isMap: (value: unknown): value is Map<unknown, unknown> => brand(value, mapSize),
  isMapIterator: (value: unknown): boolean =>
    typeof value === "object" && value !== null && Object.getPrototypeOf(value) === mapIterProto,
  isModuleNamespaceObject: (value: unknown): boolean => {
    if (typeof value !== "object" || value === null || Object.getPrototypeOf(value) !== null) return false;
    const desc = Object.getOwnPropertyDescriptor(value, Symbol.toStringTag);
    return desc?.value === "Module" && !desc.writable && !desc.enumerable && !desc.configurable;
  },
  isNativeError: (value: unknown): value is Error => Error.isError(value),
  isNumberObject,
  isPromise: (value: unknown): value is Promise<unknown> => {
    if (typeof value !== "object" || value === null) return false;
    try {
      promiseState(value as Promise<unknown>);
      return true;
    } catch {
      return false;
    }
  },
  isProxy: (value: unknown): boolean => nativeIsProxy(value),
  isRegExp: (value: unknown): value is RegExp => {
    if (typeof value !== "object" || value === null || regExpDotAll === undefined) return false;
    try {
      return typeof regExpDotAll.call(value) === "boolean";
    } catch {
      return false;
    }
  },
  isSet: (value: unknown): value is Set<unknown> => brand(value, setSize),
  isSetIterator: (value: unknown): boolean =>
    typeof value === "object" && value !== null && Object.getPrototypeOf(value) === setIterProto,
  isSharedArrayBuffer,
  isStringObject,
  isSymbolObject,
  isTypedArray: (value: unknown): value is ArrayBufferView => typedTag(value) !== undefined,
  isUint8Array: (value: unknown): value is Uint8Array => typedTag(value) === "Uint8Array",
  isUint8ClampedArray: (value: unknown): value is Uint8ClampedArray => typedTag(value) === "Uint8ClampedArray",
  isUint16Array: (value: unknown): value is Uint16Array => typedTag(value) === "Uint16Array",
  isUint32Array: (value: unknown): value is Uint32Array => typedTag(value) === "Uint32Array",
  isWeakMap: (value: unknown): value is WeakMap<object, unknown> => isWeak(value, weakMapHas),
  isWeakSet: (value: unknown): value is WeakSet<object> => isWeak(value, weakSetHas),
};

const util: typeof Declared.default = {
  callbackify,
  debug,
  debuglog,
  deprecate,
  format,
  formatWithOptions,
  inherits,
  inspect,
  isDeepStrictEqual,
  parseArgs,
  promisify,
  stripVTControlCharacters,
  styleText,
  TextDecoder,
  TextEncoder,
  toUSVString,
  types,
};

export default util;
