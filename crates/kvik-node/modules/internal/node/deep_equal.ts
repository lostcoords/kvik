/**
 * Deep structural equality (`isDeepStrictEqual` and `isDeepEqual`) shared by `node:util` and `node:assert`.
 */

import { types } from "node:util";

/** Own enumerable string and symbol keys of `value`, optionally skipping integer array/typed-array indexes. */
function ownEnumerableKeys(value: object, skipIndexes: boolean): (string | symbol)[] {
  const names = Object.keys(value);
  const keys: (string | symbol)[] = skipIndexes ? names.filter((key) => !/^(0|[1-9][0-9]*)$/.test(key)) : names;
  for (const sym of Object.getOwnPropertySymbols(value)) {
    if (Object.prototype.propertyIsEnumerable.call(value, sym)) keys.push(sym);
  }
  return keys;
}

/** Whether `a` and `b` have identical byte contents. */
function bytesEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.byteLength !== b.byteLength) return false;
  for (let i = 0; i < a.byteLength; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

const BOXED_CHECKS: ReadonlyArray<readonly [string, () => unknown]> = [
  ["Boolean", Boolean.prototype.valueOf],
  ["Number", Number.prototype.valueOf],
  ["String", String.prototype.valueOf],
  ["Symbol", Symbol.prototype.valueOf],
  ["BigInt", BigInt.prototype.valueOf],
];

/** Return `[kind, primitiveValue]` using the saved built-in `valueOf` if `value` is a boxed primitive. */
function unbox(value: object): readonly [string, unknown] | undefined {
  for (const [kind, check] of BOXED_CHECKS) {
    try {
      return [kind, check.call(value)];
    } catch {}
  }
  return undefined;
}

const typedArrayTag = Object.getOwnPropertyDescriptor(
  Object.getPrototypeOf(Uint8Array.prototype),
  Symbol.toStringTag,
)?.get;
const dateGetTime = Date.prototype.getTime;
const urlHref = Object.getOwnPropertyDescriptor(URL.prototype, "href")?.get;

function isUrl(value: object): boolean {
  if (urlHref === undefined) return false;
  try {
    urlHref.call(value);
    return true;
  } catch {
    return false;
  }
}

function isArguments(value: object): boolean {
  return Object.prototype.toString.call(value) === "[object Arguments]";
}

/** Bidirectional cycle-tracking memo for nested structural comparison. */
interface Memo {
  a: Map<object, number>;
  b: Map<object, number>;
  count: number;
}

/** Compare two `Set` instances with unordered element matching. */
function setsEqual(a: Set<unknown>, b: Set<unknown>, strict: boolean, memo: Memo): boolean {
  if (a.size !== b.size) return false;
  const unmatched: unknown[] = [];
  for (const item of a) {
    if (b.has(item)) continue;
    if ((typeof item !== "object" || item === null) && strict) return false;
    unmatched.push(item);
  }
  if (unmatched.length === 0) return true;
  const candidates: unknown[] = [];
  for (const item of b) {
    if (!a.has(item)) candidates.push(item);
  }
  if (unmatched.length !== candidates.length) return false;
  const used = new Uint8Array(candidates.length);
  for (const left of unmatched) {
    let found = false;
    for (let i = 0; i < candidates.length; i++) {
      if (used[i] === 0 && compare(left, candidates[i], strict, memo)) {
        used[i] = 1;
        found = true;
        break;
      }
    }
    if (!found) return false;
  }
  return true;
}

/** Compare two `Map` instances with unordered entry matching (handles swapped equal object keys). */
function mapsEqual(a: Map<unknown, unknown>, b: Map<unknown, unknown>, strict: boolean, memo: Memo): boolean {
  if (a.size !== b.size) return false;
  const matchedRight = new Set<unknown>();
  const unmatched: [unknown, unknown][] = [];
  for (const [key, value] of a) {
    if (b.has(key) && compare(value, b.get(key), strict, memo)) {
      matchedRight.add(key);
      continue;
    }
    if ((typeof key !== "object" || key === null) && strict) return false;
    unmatched.push([key, value]);
  }
  if (unmatched.length === 0) return true;
  const candidates: [unknown, unknown][] = [];
  for (const [key, value] of b) {
    if (!matchedRight.has(key)) candidates.push([key, value]);
  }
  if (unmatched.length !== candidates.length) return false;
  const used = new Uint8Array(candidates.length);
  for (const [leftKey, leftVal] of unmatched) {
    let found = false;
    for (let i = 0; i < candidates.length; i++) {
      const [rightKey, rightVal] = candidates[i] as [unknown, unknown];
      if (used[i] === 0 && compare(leftKey, rightKey, strict, memo) && compare(leftVal, rightVal, strict, memo)) {
        used[i] = 1;
        found = true;
        break;
      }
    }
    if (!found) return false;
  }
  return true;
}

/** Compare float typed arrays element-wise in loose mode so `+0` equals `-0`. */
function floatArrayEqual(a: Float32Array | Float64Array, b: Float32Array | Float64Array): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i] as number;
    const right = b[i] as number;
    if (left !== right && !(Number.isNaN(left) && Number.isNaN(right))) return false;
  }
  return true;
}

/**
 * Compare built-in internal slots (Array, Date, RegExp, Error, Buffers, TypedArrays, Boxed primitives, Map, Set, URL,
 * Promise, WeakMap, WeakSet, Arguments). Returns `false` on mismatch, `true` if integer indexes were already compared,
 * or `undefined` to proceed with full property comparison.
 */
function compareBuiltins(a: object, b: object, strict: boolean, memo: Memo): boolean | undefined {
  if (
    types.isPromise(a) ||
    types.isPromise(b) ||
    types.isWeakMap(a) ||
    types.isWeakMap(b) ||
    types.isWeakSet(a) ||
    types.isWeakSet(b)
  ) {
    return false;
  }

  const aArr = Array.isArray(a);
  if (aArr !== Array.isArray(b)) return false;
  if (aArr) {
    const la = a as unknown[];
    const lb = b as unknown[];
    if (la.length !== lb.length) return false;
    for (let i = 0; i < la.length; i++) {
      if (strict && Object.hasOwn(la, i) !== Object.hasOwn(lb, i)) return false;
      if (!compare(la[i], lb[i], strict, memo)) return false;
    }
    return true;
  }

  if (strict && isArguments(a) !== isArguments(b)) return false;

  const aDate = types.isDate(a);
  if (aDate !== types.isDate(b)) return false;
  if (aDate) return Object.is(dateGetTime.call(a), dateGetTime.call(b)) ? undefined : false;

  const aRe = types.isRegExp(a);
  if (aRe !== types.isRegExp(b)) return false;
  if (aRe) {
    return a.source === (b as RegExp).source &&
      a.flags === (b as RegExp).flags &&
      a.lastIndex === (b as RegExp).lastIndex
      ? undefined
      : false;
  }

  const aErr = Error.isError(a);
  if (aErr !== Error.isError(b)) return false;
  if (aErr) {
    const ea = a as Error & { cause?: unknown; errors?: unknown };
    const eb = b as Error & { cause?: unknown; errors?: unknown };
    if (ea.name !== eb.name || ea.message !== eb.message) return false;
    if (Object.hasOwn(ea, "cause") !== Object.hasOwn(eb, "cause")) return false;
    if (Object.hasOwn(ea, "cause") && !compare(ea.cause, eb.cause, strict, memo)) return false;
    if (Object.hasOwn(ea, "errors") !== Object.hasOwn(eb, "errors")) return false;
    if (Object.hasOwn(ea, "errors") && !compare(ea.errors, eb.errors, strict, memo)) return false;
    return undefined;
  }

  const aUrl = isUrl(a);
  if (aUrl !== isUrl(b)) return false;
  if (aUrl) return urlHref?.call(a) === urlHref?.call(b) ? undefined : false;

  const aView = ArrayBuffer.isView(a);
  if (aView !== ArrayBuffer.isView(b)) return false;
  if (aView) {
    const va = a as ArrayBufferView;
    const vb = b as ArrayBufferView;
    const aDv = types.isDataView(a);
    if (aDv !== types.isDataView(b)) return false;
    const tagA = aDv ? undefined : typedArrayTag?.call(va);
    const tagB = aDv ? undefined : typedArrayTag?.call(vb);
    if (tagA !== tagB) return false;
    if (!strict && (tagA === "Float32Array" || tagA === "Float64Array")) {
      if (!floatArrayEqual(va as Float32Array | Float64Array, vb as Float32Array | Float64Array)) return false;
    } else if (
      !bytesEqual(
        new Uint8Array(va.buffer, va.byteOffset, va.byteLength),
        new Uint8Array(vb.buffer, vb.byteOffset, vb.byteLength),
      )
    ) {
      return false;
    }
    return !aDv ? true : undefined;
  }

  const aAb = types.isArrayBuffer(a);
  if (aAb !== types.isArrayBuffer(b)) return false;
  if (aAb) return bytesEqual(new Uint8Array(a as ArrayBuffer), new Uint8Array(b as ArrayBuffer)) ? undefined : false;

  const aSab = types.isSharedArrayBuffer(a);
  if (aSab !== types.isSharedArrayBuffer(b)) return false;
  if (aSab) {
    return bytesEqual(new Uint8Array(a as SharedArrayBuffer), new Uint8Array(b as SharedArrayBuffer))
      ? undefined
      : false;
  }

  const aBox = unbox(a);
  const bBox = unbox(b);
  if ((aBox === undefined) !== (bBox === undefined)) return false;
  if (aBox !== undefined && bBox !== undefined) {
    if (aBox[0] !== bBox[0]) return false;
    // biome-ignore lint/suspicious/noDoubleEquals: loose deepEqual compares boxed primitive values with abstract equality.
    const same = strict ? Object.is(aBox[1], bBox[1]) : aBox[1] == bBox[1];
    return same ? undefined : false;
  }

  const aSet = types.isSet(a);
  if (aSet !== types.isSet(b)) return false;
  if (aSet) return setsEqual(a as Set<unknown>, b as Set<unknown>, strict, memo) ? undefined : false;

  const aMap = types.isMap(a);
  if (aMap !== types.isMap(b)) return false;
  if (aMap) return mapsEqual(a as Map<unknown, unknown>, b as Map<unknown, unknown>, strict, memo) ? undefined : false;

  return undefined;
}

/** Recursive structural comparison with cycle tracking. */
function compare(a: unknown, b: unknown, strict: boolean, memo: Memo): boolean {
  if (strict ? Object.is(a, b) : a === b) return true;
  const aIsObj = typeof a === "object" && a !== null;
  const bIsObj = typeof b === "object" && b !== null;
  if (!aIsObj || !bIsObj) {
    if (aIsObj !== bIsObj) return false;
    // biome-ignore lint/suspicious/noDoubleEquals: loose deepEqual intentionally uses abstract equality for primitives.
    return strict ? false : a == b;
  }
  if (strict) {
    if (Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
    if (Object.prototype.toString.call(a) !== Object.prototype.toString.call(b)) return false;
  }

  const seenA = memo.a.get(a);
  if (seenA !== undefined) return memo.b.get(b) === seenA;
  if (memo.b.has(b)) return false;

  const id = ++memo.count;
  memo.a.set(a, id);
  memo.b.set(b, id);
  try {
    const builtin = compareBuiltins(a, b, strict, memo);
    if (builtin === false) return false;
    const skipIndexes = builtin === true;
    const keysA = ownEnumerableKeys(a, skipIndexes);
    const keysB = ownEnumerableKeys(b, skipIndexes);
    if (keysA.length !== keysB.length) return false;
    const recA = a as Record<PropertyKey, unknown>;
    const recB = b as Record<PropertyKey, unknown>;
    for (const key of keysA) {
      if (!Object.prototype.propertyIsEnumerable.call(b, key)) return false;
      if (!compare(recA[key], recB[key], strict, memo)) return false;
    }
    return true;
  } finally {
    memo.a.delete(a);
    memo.b.delete(b);
  }
}

/** Whether `val1` and `val2` are deeply strictly equal, as `util.isDeepStrictEqual` of Node defines it. */
export function isDeepStrictEqual(val1: unknown, val2: unknown): boolean {
  return compare(val1, val2, true, { a: new Map(), b: new Map(), count: 0 });
}

/** Whether `val1` and `val2` are deeply loosely equal, as `assert.deepEqual` of Node defines it. */
export function isDeepEqual(val1: unknown, val2: unknown): boolean {
  return compare(val1, val2, false, { a: new Map(), b: new Map(), count: 0 });
}
