/**
 * The utilities of Node: `format`, `formatWithOptions`, `inspect`, `promisify`, `callbackify`, `types`,
 * `isDeepStrictEqual`, `styleText`, `stripVTControlCharacters`, `parseArgs`, `debuglog`, `deprecate`, `inherits`,
 * `toUSVString`, `TextEncoder`, and `TextDecoder`.
 */
declare module "node:util" {
  export interface InspectOptions {
    showHidden?: boolean;
    depth?: number | null;
    colors?: boolean;
    customInspect?: boolean;
    showProxy?: boolean;
    maxArrayLength?: number;
    maxStringLength?: number;
    breakLength?: number;
    compact?: number | false;
    sorted?: boolean;
    getters?: boolean;
    numericSeparator?: boolean;
  }

  export interface StyleTextOptions {
    validateStream?: boolean;
    stream?: { isTTY?: boolean };
  }

  export interface ParseArgsOptionConfig {
    type: "string" | "boolean";
    multiple?: boolean;
    short?: string;
    default?: string | boolean | string[] | boolean[];
  }

  export interface ParseArgsConfig {
    args?: string[];
    options?: Record<string, ParseArgsOptionConfig>;
    strict?: boolean;
    allowPositionals?: boolean;
    allowNegative?: boolean;
    tokens?: boolean;
  }

  export type ParseArgsToken =
    | {
        kind: "option";
        name: string;
        rawName: string;
        index: number;
        value: string | undefined;
        inlineValue: boolean | undefined;
      }
    | { kind: "positional"; index: number; value: string }
    | { kind: "option-terminator"; index: number };

  export interface ParseArgsResult {
    values: Record<string, string | boolean | (string | boolean)[] | undefined>;
    positionals: string[];
    tokens?: ParseArgsToken[];
  }

  export type DebugLoggerFunction = (...args: unknown[]) => void;

  export interface DebugLogger extends DebugLoggerFunction {
    readonly enabled: boolean;
  }

  export function format(...args: unknown[]): string;
  export function formatWithOptions(inspectOptions: InspectOptions, ...args: unknown[]): string;

  export const inspect: {
    (value: unknown, options?: InspectOptions): string;
    (value: unknown, showHidden?: boolean, depth?: number | null, colors?: boolean): string;
    readonly custom: symbol;
    defaultOptions: Required<InspectOptions>;
    colors: Record<string, [number, number]>;
    styles: Record<string, string>;
  };

  export const promisify: {
    <T extends (...args: never[]) => unknown>(original: T): (...args: unknown[]) => Promise<unknown>;
    readonly custom: symbol;
  };

  export function callbackify<T extends (...args: never[]) => Promise<unknown>>(
    original: T,
  ): (...args: unknown[]) => void;

  export function isDeepStrictEqual(val1: unknown, val2: unknown): boolean;
  export function styleText(format: string | readonly string[], text: string, options?: StyleTextOptions): string;
  export function stripVTControlCharacters(str: string): string;
  export function parseArgs(config?: ParseArgsConfig): ParseArgsResult;
  export function debuglog(section: string, callback?: (fn: DebugLoggerFunction) => void): DebugLogger;
  export const debug: typeof debuglog;
  export function deprecate<T extends (...args: never[]) => unknown>(fn: T, msg: string, code?: string): T;
  export function inherits(ctor: unknown, superCtor: unknown): void;
  export function toUSVString(input: string): string;

  export const TextEncoder: typeof import("kvik:internal/web/encoding").TextEncoder;
  export const TextDecoder: typeof import("kvik:internal/web/encoding").TextDecoder;

  export const types: {
    isAnyArrayBuffer: (value: unknown) => value is ArrayBufferLike;
    isArgumentsObject: (value: unknown) => boolean;
    isArrayBuffer: (value: unknown) => value is ArrayBuffer;
    isArrayBufferView: (value: unknown) => value is ArrayBufferView;
    isAsyncFunction: (value: unknown) => boolean;
    isBigInt64Array: (value: unknown) => value is BigInt64Array;
    // biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
    isBigIntObject: (value: unknown) => value is BigInt;
    isBigUint64Array: (value: unknown) => value is BigUint64Array;
    // biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
    isBooleanObject: (value: unknown) => value is Boolean;
    isBoxedPrimitive: (value: unknown) => boolean;
    isCryptoKey: (value: unknown) => boolean;
    isDataView: (value: unknown) => value is DataView;
    isDate: (value: unknown) => value is Date;
    isExternal: (value: unknown) => boolean;
    isFloat16Array: (value: unknown) => boolean;
    isFloat32Array: (value: unknown) => value is Float32Array;
    isFloat64Array: (value: unknown) => value is Float64Array;
    isGeneratorFunction: (value: unknown) => boolean;
    isGeneratorObject: (value: unknown) => boolean;
    isInt8Array: (value: unknown) => value is Int8Array;
    isInt16Array: (value: unknown) => value is Int16Array;
    isInt32Array: (value: unknown) => value is Int32Array;
    isKeyObject: (value: unknown) => boolean;
    isMap: (value: unknown) => value is Map<unknown, unknown>;
    isMapIterator: (value: unknown) => boolean;
    isModuleNamespaceObject: (value: unknown) => boolean;
    isNativeError: (value: unknown) => value is Error;
    // biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
    isNumberObject: (value: unknown) => value is Number;
    isPromise: (value: unknown) => value is Promise<unknown>;
    isProxy: (value: unknown) => boolean;
    isRegExp: (value: unknown) => value is RegExp;
    isSet: (value: unknown) => value is Set<unknown>;
    isSetIterator: (value: unknown) => boolean;
    isSharedArrayBuffer: (value: unknown) => value is SharedArrayBuffer;
    // biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
    isStringObject: (value: unknown) => value is String;
    // biome-ignore lint/complexity/noBannedTypes: Node's util.types narrows specifically to wrapper objects.
    isSymbolObject: (value: unknown) => value is Symbol;
    isTypedArray: (value: unknown) => value is ArrayBufferView;
    isUint8Array: (value: unknown) => value is Uint8Array;
    isUint8ClampedArray: (value: unknown) => value is Uint8ClampedArray;
    isUint16Array: (value: unknown) => value is Uint16Array;
    isUint32Array: (value: unknown) => value is Uint32Array;
    isWeakMap: (value: unknown) => value is WeakMap<object, unknown>;
    isWeakSet: (value: unknown) => value is WeakSet<object>;
  };

  const util: {
    callbackify: typeof callbackify;
    debug: typeof debug;
    debuglog: typeof debuglog;
    deprecate: typeof deprecate;
    format: typeof format;
    formatWithOptions: typeof formatWithOptions;
    inherits: typeof inherits;
    inspect: typeof inspect;
    isDeepStrictEqual: typeof isDeepStrictEqual;
    parseArgs: typeof parseArgs;
    promisify: typeof promisify;
    stripVTControlCharacters: typeof stripVTControlCharacters;
    styleText: typeof styleText;
    TextDecoder: typeof TextDecoder;
    TextEncoder: typeof TextEncoder;
    toUSVString: typeof toUSVString;
    types: typeof types;
  };
  export default util;
}

/** The type checks of `node:util`, exported directly as `node:util/types`. */
declare module "node:util/types" {
  import { types } from "node:util";

  export const isAnyArrayBuffer: typeof types.isAnyArrayBuffer;
  export const isArgumentsObject: typeof types.isArgumentsObject;
  export const isArrayBuffer: typeof types.isArrayBuffer;
  export const isArrayBufferView: typeof types.isArrayBufferView;
  export const isAsyncFunction: typeof types.isAsyncFunction;
  export const isBigInt64Array: typeof types.isBigInt64Array;
  export const isBigIntObject: typeof types.isBigIntObject;
  export const isBigUint64Array: typeof types.isBigUint64Array;
  export const isBooleanObject: typeof types.isBooleanObject;
  export const isBoxedPrimitive: typeof types.isBoxedPrimitive;
  export const isCryptoKey: typeof types.isCryptoKey;
  export const isDataView: typeof types.isDataView;
  export const isDate: typeof types.isDate;
  export const isExternal: typeof types.isExternal;
  export const isFloat16Array: typeof types.isFloat16Array;
  export const isFloat32Array: typeof types.isFloat32Array;
  export const isFloat64Array: typeof types.isFloat64Array;
  export const isGeneratorFunction: typeof types.isGeneratorFunction;
  export const isGeneratorObject: typeof types.isGeneratorObject;
  export const isInt8Array: typeof types.isInt8Array;
  export const isInt16Array: typeof types.isInt16Array;
  export const isInt32Array: typeof types.isInt32Array;
  export const isKeyObject: typeof types.isKeyObject;
  export const isMap: typeof types.isMap;
  export const isMapIterator: typeof types.isMapIterator;
  export const isModuleNamespaceObject: typeof types.isModuleNamespaceObject;
  export const isNativeError: typeof types.isNativeError;
  export const isNumberObject: typeof types.isNumberObject;
  export const isPromise: typeof types.isPromise;
  export const isProxy: typeof types.isProxy;
  export const isRegExp: typeof types.isRegExp;
  export const isSet: typeof types.isSet;
  export const isSetIterator: typeof types.isSetIterator;
  export const isSharedArrayBuffer: typeof types.isSharedArrayBuffer;
  export const isStringObject: typeof types.isStringObject;
  export const isSymbolObject: typeof types.isSymbolObject;
  export const isTypedArray: typeof types.isTypedArray;
  export const isUint8Array: typeof types.isUint8Array;
  export const isUint8ClampedArray: typeof types.isUint8ClampedArray;
  export const isUint16Array: typeof types.isUint16Array;
  export const isUint32Array: typeof types.isUint32Array;
  export const isWeakMap: typeof types.isWeakMap;
  export const isWeakSet: typeof types.isWeakSet;
  const all: typeof types;
  export default all;
}
