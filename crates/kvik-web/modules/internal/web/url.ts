/**
 * The web classes `URL` and `URLSearchParams` on the WHATWG URL parser of the Rust `url` crate. `kvik:internal/web`
 * installs them as globals.
 */
import {
  type UrlParts as NativeUrlParts,
  parseQuery,
  parseUrl,
  serializeQuery,
  type UrlComponent,
  updateUrl,
} from "kvik:internal/web/native";
import { pairIterable, pairsOf, usvString, webClass } from "kvik:internal/web/webidl";

type Pair = [name: string, value: string];

/** The key of the method that `inspect` calls, as `util.inspect` of Node does. */
const INSPECT = Symbol.for("nodejs.util.inspect.custom");

/** The `inspect` that a custom method of `INSPECT` gets. */
type Inspect = (value: unknown, options?: object) => string;

interface UrlParts {
  href: string;
  origin: string;
  protocol: string;
  username: string;
  password: string;
  host: string;
  hostname: string;
  port: string;
  pathname: string;
  search: string;
  hash: string;
}

interface UrlState {
  parts: UrlParts;
  /** The object of `searchParams`, made at its first read. */
  query: URLSearchParams | undefined;
}

/** Unpack the native URL values once. */
function partsOf(values: NativeUrlParts): UrlParts {
  const [href, origin, protocol, username, password, host, hostname, port, pathname, search, hash] = values;
  return { href, origin, protocol, username, password, host, hostname, port, pathname, search, hash };
}

interface QueryState {
  list: Pair[];
  /** The URL whose query the list holds. A change of the list sets the query of the URL. */
  url: URL | undefined;
}

const urls = new WeakMap<URL, UrlState>();
const queries = new WeakMap<URLSearchParams, QueryState>();

/** The state of a `URL`, or the `TypeError` of Node for another `this`. */
function urlState(value: unknown): UrlState {
  const state = urls.get(value as URL);
  if (state === undefined) throw new TypeError("Receiver must be an instance of class URL");
  return state;
}

/** The state of a `URLSearchParams`, or the `ERR_INVALID_THIS` of Node for another `this`. */
function queryState(value: unknown): QueryState {
  const state = queries.get(value as URLSearchParams);
  if (state === undefined) {
    throw Object.assign(new TypeError('Value of "this" must be of type URLSearchParams'), { code: "ERR_INVALID_THIS" });
  }
  return state;
}

/** The error of Node for a pair of a query that is not two values. */
const invalidTuple = (): TypeError =>
  Object.assign(new TypeError("Each query pair must be an iterable [name, value] tuple"), {
    code: "ERR_INVALID_TUPLE",
  });

/** The parts of `url` against `base`, or `undefined` when either one is not valid. */
function parse(url: string | URL, base?: string | URL): UrlParts | undefined {
  const input = usvString(url);
  const parts = parseUrl(input, base === undefined ? undefined : usvString(base));
  return parts === undefined ? undefined : partsOf(parts);
}

/** A new `URL` with `parts`. It skips the constructor. */
function urlOf(parts: UrlParts): URL {
  const url = Object.create(URL.prototype) as URL;
  urls.set(url, { parts, query: undefined });
  return url;
}

/** Run the setter of `component` with `value`. A refused value keeps the URL, as the URL Standard says. */
function setComponent(url: unknown, component: UrlComponent, value: unknown): UrlState {
  const state = urlState(url);
  const parts = updateUrl(state.parts.href, component, usvString(value));
  if (parts !== undefined) state.parts = partsOf(parts);
  return state;
}

/** Give the object of `searchParams` the pairs of the new query of the URL. */
function refreshQuery(state: UrlState): void {
  if (state.query !== undefined) queryState(state.query).list = parseQuery(state.parts.search.slice(1));
}

/** Set the query of the URL of `state` to its list. An empty list removes the query. */
function updateQuery(state: QueryState): void {
  if (state.url === undefined) return;
  const url = urlState(state.url);
  url.parts = partsOf(updateUrl(url.parts.href, "search", serializeQuery(state.list)));
}

/** The error of a URL that does not parse, as Node gives it: `Invalid URL`, with the code, the input, and the base. */
export function invalidUrl(input: string, base?: string): TypeError {
  const error = Object.assign(new TypeError("Invalid URL"), { code: "ERR_INVALID_URL", input });
  return base === undefined ? error : Object.assign(error, { base });
}

export class URL {
  constructor(url: string | URL, baseValue?: string | URL) {
    const input = usvString(url);
    const base = baseValue === undefined ? undefined : usvString(baseValue);
    const values = parseUrl(input, base);
    if (values === undefined) throw invalidUrl(input, base);
    urls.set(this, { parts: partsOf(values), query: undefined });
  }

  /** The URL of `url` against `base`, or `null` when either one is not valid. */
  static parse(url: string | URL, base?: string | URL): URL | null {
    const parts = parse(url, base);
    return parts === undefined ? null : urlOf(parts);
  }

  /** Whether `url` against `base` is a valid URL. */
  static canParse(url: string | URL, base?: string | URL): boolean {
    return parse(url, base) !== undefined;
  }

  get href(): string {
    return urlState(this).parts.href;
  }

  set href(value: string) {
    const state = urlState(this);
    const input = usvString(value);
    const values = parseUrl(input, undefined);
    if (values === undefined) throw invalidUrl(input);
    state.parts = partsOf(values);
    refreshQuery(state);
  }

  get origin(): string {
    return urlState(this).parts.origin;
  }

  get search(): string {
    return urlState(this).parts.search;
  }

  set search(value: string) {
    refreshQuery(setComponent(this, "search", value));
  }

  get searchParams(): URLSearchParams {
    const state = urlState(this);
    if (state.query === undefined) {
      const query = new URLSearchParams(state.parts.search);
      queryState(query).url = this;
      state.query = query;
    }
    return state.query;
  }

  declare protocol: string;
  declare username: string;
  declare password: string;
  declare host: string;
  declare hostname: string;
  declare port: string;
  declare pathname: string;
  declare hash: string;

  toString(): string {
    return urlState(this).parts.href;
  }

  toJSON(): string {
    return urlState(this).parts.href;
  }
}

for (const component of ["protocol", "username", "password", "host", "hostname", "port", "pathname", "hash"] as const) {
  Object.defineProperty(URL.prototype, component, {
    get(this: URL): string {
      return urlState(this).parts[component];
    },
    set(this: URL, value: string) {
      setComponent(this, component, value);
    },
    configurable: true,
  });
}

export class URLSearchParams {
  constructor(init: unknown = "") {
    queries.set(this, { list: initPairs(init), url: undefined });
  }

  /** The count of pairs. */
  get size(): number {
    return queryState(this).list.length;
  }

  /** Add a pair at the end. */
  append(name: string, value: string): void {
    const state = queryState(this);
    state.list.push([usvString(name), usvString(value)]);
    updateQuery(state);
  }

  /** Remove each pair with `name`, and with `value` when it is given. */
  delete(nameValue: string, inputValue?: string): void {
    const state = queryState(this);
    const name = usvString(nameValue);
    const value = inputValue === undefined ? undefined : usvString(inputValue);
    state.list = state.list.filter((pair) => pair[0] !== name || (value !== undefined && pair[1] !== value));
    updateQuery(state);
  }

  /** The value of the first pair with `name`, or `null`. */
  get(nameValue: string): string | null {
    const state = queryState(this);
    const name = usvString(nameValue);
    return state.list.find((pair) => pair[0] === name)?.[1] ?? null;
  }

  /** The values of the pairs with `name`, in order. */
  getAll(nameValue: string): string[] {
    const state = queryState(this);
    const name = usvString(nameValue);
    return state.list.filter((pair) => pair[0] === name).map((pair) => pair[1]);
  }

  /** Whether a pair has `name`, and `value` when it is given. */
  has(nameValue: string, inputValue?: string): boolean {
    const state = queryState(this);
    const name = usvString(nameValue);
    const value = inputValue === undefined ? undefined : usvString(inputValue);
    return state.list.some((pair) => pair[0] === name && (value === undefined || pair[1] === value));
  }

  /**
   * Give the first pair with `name` the value `value`, and remove the other pairs with `name`. Without a pair with
   * `name`, add a pair at the end.
   */
  set(nameValue: string, inputValue: string): void {
    const state = queryState(this);
    const name = usvString(nameValue);
    const value = usvString(inputValue);
    const first = state.list.findIndex((pair) => pair[0] === name);
    if (first < 0) state.list.push([name, value]);
    else {
      state.list[first] = [name, value];
      state.list = state.list.filter((pair, index) => index <= first || pair[0] !== name);
    }
    updateQuery(state);
  }

  /** Sort the pairs by name in UTF-16 code unit order. Pairs with equal names keep their order. */
  sort(): void {
    const state = queryState(this);
    state.list.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
    updateQuery(state);
  }

  /** The `application/x-www-form-urlencoded` string of the pairs, without a `?`. */
  toString(): string {
    return serializeQuery(queryState(this).list);
  }

  declare forEach: (
    callback: (value: string, name: string, parent: URLSearchParams) => void,
    thisArg?: unknown,
  ) => void;
  declare entries: () => URLSearchParamsIterator<[string, string]>;
  declare keys: () => URLSearchParamsIterator<string>;
  declare values: () => URLSearchParamsIterator<string>;
  declare [Symbol.iterator]: () => URLSearchParamsIterator<[string, string]>;
}

/** The pairs of `init`: pairs of an iterable, the properties of an object, or a query string with an optional `?`. */
function initPairs(init: unknown): Pair[] {
  if ((typeof init === "object" || typeof init === "function") && init !== null)
    return pairsOf(init, usvString, invalidTuple);
  const text = usvString(init);
  return parseQuery(text.startsWith("?") ? text.slice(1) : text);
}

/** The `application/x-www-form-urlencoded` string of `value` when it is a `URLSearchParams`, or `undefined`. */
export function queryOf(value: unknown): string | undefined {
  const state = queries.get(value as URLSearchParams);
  return state === undefined ? undefined : serializeQuery(state.list);
}

webClass(URL, "URL");
webClass(URLSearchParams, "URLSearchParams");
pairIterable(URLSearchParams, (target) => queryState(target).list);

Object.defineProperty(URL.prototype, INSPECT, {
  configurable: true,
  writable: true,
  /** The text of the URL in `console.log`, with its fields in the order of Node. */
  value: function (this: URL, _depth: number, options: object, inspect: Inspect): string {
    const fields = {
      href: this.href,
      origin: this.origin,
      protocol: this.protocol,
      username: this.username,
      password: this.password,
      host: this.host,
      hostname: this.hostname,
      port: this.port,
      pathname: this.pathname,
      search: this.search,
      searchParams: this.searchParams,
      hash: this.hash,
    };
    return `${this.constructor.name} ${inspect(fields, options)}`;
  },
});

Object.defineProperty(URLSearchParams.prototype, INSPECT, {
  configurable: true,
  writable: true,
  /** The text of the pairs in `console.log`, as Node writes them: `'name' => 'value'`. */
  value: function (this: URLSearchParams, depth: number, options: { breakLength?: number }, inspect: Inspect): string {
    const inner = { ...options, depth: depth - 1 };
    const output = queryState(this).list.map((pair) => `${inspect(pair[0], inner)} => ${inspect(pair[1], inner)}`);
    const length = output.reduce((total, entry) => total + entry.length + 2, -2);
    const name = this.constructor.name;
    if (length > (options.breakLength ?? 80)) return `${name} {\n  ${output.join(",\n  ")} }`;
    return output.length > 0 ? `${name} { ${output.join(", ")} }` : `${name} {}`;
  },
});
