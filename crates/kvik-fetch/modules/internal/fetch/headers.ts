/** The web class `Headers` of the Fetch Standard. `kvik:internal/web` installs it as a global. */
import { byteString, illegalInvocation, pairIterable, pairsOf, webClass } from "kvik:internal/web/webidl";

/** A header list: the names keep the case of their first use, and a name can repeat. */
type HeaderList = [name: string, value: string][];

interface HeadersState {
  list: HeaderList;
  /** An immutable object throws a `TypeError` at each change, as the headers of a fetched response. */
  immutable: boolean;
}

const states = new WeakMap<Headers, HeadersState>();

function headersState(value: unknown): HeadersState {
  const state = states.get(value as Headers);
  if (state === undefined) throw illegalInvocation();
  return state;
}

/** The characters of an HTTP token, which is the form of a header name and a method. */
const TOKEN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;

/** Whether `text` is an HTTP token. */
export function isToken(text: string): boolean {
  return TOKEN.test(text);
}

/** The header name of `value` for the method `method`. A name that is not an HTTP token throws a `TypeError`. */
function headerNameOf(value: unknown, method: string): string {
  const name = byteString(value);
  if (!isToken(name)) throw new TypeError(`Headers.${method}: "${name}" is an invalid header name.`);
  return name;
}

/**
 * The header value of `value` without its leading and trailing tabs, spaces, and line breaks. A value with a NUL or a
 * line break inside throws a `TypeError`.
 */
function headerValueOf(value: unknown, method: string): string {
  const text = byteString(value).replace(/^[\t\n\r ]+|[\t\n\r ]+$/g, "");
  if (/[\0\n\r]/.test(text)) throw new TypeError(`Headers.${method}: "${text}" is an invalid header value.`);
  return text;
}

/** Append a header to `list`. A repeated name takes the case of its first use, as the Fetch Standard says. */
function appendHeader(list: HeaderList, name: string, value: string): void {
  const lower = name.toLowerCase();
  list.push([list.find((pair) => pair[0].toLowerCase() === lower)?.[0] ?? name, value]);
}

function checkMutable(state: HeadersState): void {
  if (state.immutable) throw new TypeError("immutable");
}

/** The values of `name` in `list`, joined with `, `, or `null` when `list` has no such name. */
function combined(list: HeaderList, name: string): string | null {
  const lower = name.toLowerCase();
  const values = list.filter((pair) => pair[0].toLowerCase() === lower).map((pair) => pair[1]);
  return values.length === 0 ? null : values.join(", ");
}

/**
 * The pairs that `Headers` iterates: the names in lower case and in order, each with its combined value. Each
 * `set-cookie` value stays its own pair.
 */
function sortAndCombine(list: HeaderList): [string, string][] {
  const names = [...new Set(list.map((pair) => pair[0].toLowerCase()))].sort();
  return names.flatMap((name): [string, string][] =>
    name === "set-cookie"
      ? list.filter((pair) => pair[0].toLowerCase() === name).map((pair) => [name, pair[1]])
      : [[name, combined(list, name) as string]],
  );
}

/** The error of Node for an item of the init of `Headers` that is no pair. */
function headersPairError(item: unknown, index: number, length?: number): TypeError {
  return new TypeError(
    length === undefined
      ? `Headers constructor: init[${index}] (${String(item)}) is not iterable.`
      : `Headers constructor: expected name/value pair to be length 2, found ${length}.`,
  );
}

export class Headers {
  /** A `Headers`, a record, or pairs of a name and a value. */
  constructor(init?: unknown) {
    const state: HeadersState = { list: [], immutable: false };
    states.set(this, state);
    if (init === undefined) return;
    if ((typeof init !== "object" && typeof init !== "function") || init === null) {
      throw new TypeError(
        "Headers constructor: Argument 1 could not be converted to one of: sequence<sequence<ByteString>>, record<ByteString, ByteString>.",
      );
    }
    for (const [name, value] of pairsOf(init, (value) => `${value as string}`, headersPairError)) {
      appendHeader(state.list, headerNameOf(name, "append"), headerValueOf(value, "append"));
    }
  }

  /** Add a value of `name`. */
  append(nameValue: string, inputValue: string): void {
    const state = headersState(this);
    const name = headerNameOf(nameValue, "append");
    const value = headerValueOf(inputValue, "append");
    checkMutable(state);
    appendHeader(state.list, name, value);
  }

  /** Remove each value of `name`. */
  delete(name: string): void {
    const state = headersState(this);
    const lower = headerNameOf(name, "delete").toLowerCase();
    checkMutable(state);
    state.list = state.list.filter((pair) => pair[0].toLowerCase() !== lower);
  }

  /** The values of `name` joined with `, `, or `null`. */
  get(name: string): string | null {
    const state = headersState(this);
    return combined(state.list, headerNameOf(name, "get"));
  }

  /** The values of each `set-cookie` header, in order. */
  getSetCookie(): string[] {
    return headersState(this)
      .list.filter((pair) => pair[0].toLowerCase() === "set-cookie")
      .map((pair) => pair[1]);
  }

  /** Whether a header has `name`. */
  has(name: string): boolean {
    const state = headersState(this);
    const lower = headerNameOf(name, "has").toLowerCase();
    return state.list.some((pair) => pair[0].toLowerCase() === lower);
  }

  /** Give `name` the one value `value`: replace the first value, and remove the others. */
  set(nameValue: string, inputValue: string): void {
    const state = headersState(this);
    const name = headerNameOf(nameValue, "set");
    const value = headerValueOf(inputValue, "set");
    checkMutable(state);
    const lower = name.toLowerCase();
    const first = state.list.findIndex((pair) => pair[0].toLowerCase() === lower);
    const pair = state.list[first];
    if (pair === undefined) {
      state.list.push([name, value]);
      return;
    }
    state.list[first] = [pair[0], value];
    state.list = state.list.filter((pair, index) => index <= first || pair[0].toLowerCase() !== lower);
  }

  declare forEach: (callback: (value: string, name: string, parent: Headers) => void, thisArg?: unknown) => void;
  declare entries: () => IterableIterator<[string, string]>;
  declare keys: () => IterableIterator<string>;
  declare values: () => IterableIterator<string>;
  declare [Symbol.iterator]: () => IterableIterator<[string, string]>;
}

/** A new `Headers` with the pairs of `list`. An immutable one throws a `TypeError` at each change. */
export function headersOf(list: readonly (readonly [string, string])[], immutable: boolean): Headers {
  const headers = new Headers();
  const state = headersState(headers);
  state.list = list.map(([name, value]) => [name, value]);
  state.immutable = immutable;
  return headers;
}

/** Whether `value` is a `Headers`. */
export function isHeaders(value: unknown): value is Headers {
  return states.has(value as Headers);
}

/** The header list of `headers`, in order and with each repeated name. */
export function headerList(headers: Headers): readonly (readonly [string, string])[] {
  return headersState(headers).list;
}

webClass(Headers, "Headers");
pairIterable(Headers, (target) => sortAndCombine(headersState(target).list));
