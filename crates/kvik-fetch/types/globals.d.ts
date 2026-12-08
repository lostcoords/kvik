/** The headers of a new `Headers`: a `Headers`, pairs of a name and a value, or a record of names and values. */
type HeadersInit = Headers | Iterable<Iterable<string>> | Record<string, string>;

/** An iterator of the pairs of a `Headers`. It sees each change of the headers. */
interface HeadersIterator<T> extends IteratorObject<T, BuiltinIteratorReturn, unknown> {
  [Symbol.iterator]: () => HeadersIterator<T>;
}

/**
 * The headers of a request or a response. A name ignores case. An invalid name or value throws a `TypeError`, and so
 * does a change of immutable headers, such as the headers of a fetched response.
 */
declare class Headers {
  constructor(init?: HeadersInit);
  /** Add a value of `name`. */
  append(name: string, value: string): void;
  /** Remove each value of `name`. */
  delete(name: string): void;
  /** The values of `name` joined with `, `, or `null`. */
  get(name: string): string | null;
  /** The values of each `set-cookie` header, in order. */
  getSetCookie(): string[];
  /** Whether a header has `name`. */
  has(name: string): boolean;
  /** Give `name` the one value `value`: replace the first value, and remove the others. */
  set(name: string, value: string): void;
  /**
   * Call `callback` for each name in lower case and in order, with the values joined. Each `set-cookie` value is its
   * own call.
   */
  forEach(callback: (value: string, name: string, parent: Headers) => void, thisArg?: unknown): void;
  /** The pairs that `forEach` gives. */
  entries(): HeadersIterator<[string, string]>;
  keys(): HeadersIterator<string>;
  values(): HeadersIterator<string>;
  [Symbol.iterator](): HeadersIterator<[string, string]>;
}

/** The body of a request or a response. Only a `Response` takes a `ReadableStream`. */
type BodyInit =
  | string
  | ArrayBuffer
  | SharedArrayBuffer
  | ArrayBufferView
  | URLSearchParams
  | ReadableStream<Uint8Array>;

/** The input of a `Request` and of `fetch`: an absolute URL, or a `Request`. */
type RequestInfo = Request | string;

/** What `fetch` does with a redirect: follow it, reject, or give the redirect response. */
type RequestRedirect = "follow" | "error" | "manual";

/** The options of a request. */
interface RequestInit {
  /**
   * A string, bytes, a `URLSearchParams`, or a stream, which needs `duplex: "half"`. `fetch` reads a stream in full
   * before it sends the request. A `GET` or a `HEAD` request with a body throws a `TypeError`.
   */
  body?: BodyInit | null;
  /** `half`: the request sends its whole body before the response. A stream body needs it. */
  duplex?: "half";
  /** A `Headers` gives its header list as it is. Another init gives its pairs. */
  headers?: HeadersInit;
  /**
   * The default is `GET`. The standard methods go to upper case. `CONNECT`, `TRACE`, and `TRACK` throw a
   * `TypeError`.
   */
  method?: string;
  /** The default is `follow`. */
  redirect?: RequestRedirect;
  /** A signal that aborts the request. */
  signal?: AbortSignal | null;
}

/** The body members of a `Request` and a `Response`. */
interface Body {
  /** The body as a stream, or `null`. */
  readonly body: ReadableStream<Uint8Array> | null;
  /** Whether a read, a cancel, or a new request used the body. */
  readonly bodyUsed: boolean;
  /** The body as an `ArrayBuffer`. A used or locked body rejects with a `TypeError`. */
  arrayBuffer: () => Promise<ArrayBuffer>;
  /** The body as a `Uint8Array`. A used or locked body rejects with a `TypeError`. */
  bytes: () => Promise<Uint8Array>;
  /** The body parsed as JSON. Text that is not JSON rejects with a `SyntaxError`. */
  json: () => Promise<unknown>;
  /** The body as UTF-8 text without a byte order mark. */
  text: () => Promise<string>;
}

/** An HTTP request. */
interface Request extends Body {
  readonly method: string;
  readonly url: string;
  readonly headers: Headers;
  readonly redirect: RequestRedirect;
  /** A signal that aborts when the signal of the init or of the input request aborts. */
  readonly signal: AbortSignal;
  /** Always `half`: the request sends its whole body before the response. */
  readonly duplex: "half";
}

declare var Request: {
  readonly prototype: Request;
  /** A URL that is not valid or that holds a user name or a password throws a `TypeError`. */
  new (input: RequestInfo | URL, init?: RequestInit): Request;
};

/** The options of a new response. */
interface ResponseInit {
  headers?: HeadersInit;
  /** The default is 200. A status outside 200 to 599 throws a `RangeError`. */
  status?: number;
  statusText?: string;
}

/** The kind of a response: `basic` for a fetched one, `error` for `Response.error()`, `default` for a new one. */
type ResponseType = "basic" | "cors" | "default" | "error" | "opaque" | "opaqueredirect";

/** An HTTP response. */
interface Response extends Body {
  readonly type: ResponseType;
  /** The URL of the last request of a fetch, or an empty string. */
  readonly url: string;
  /** Whether the fetch followed a redirect. */
  readonly redirected: boolean;
  readonly status: number;
  /** Whether the status is in the range 200 to 299. */
  readonly ok: boolean;
  readonly statusText: string;
  readonly headers: Headers;
}

declare var Response: {
  readonly prototype: Response;
  /** A body with the status 101, 103, 204, 205, or 304 throws a `TypeError`. */
  new (body?: BodyInit | null, init?: ResponseInit): Response;
  /** A response with the JSON text of `data`. It adds `application/json` when `init` has no `content-type`. */
  json: (data: unknown, init?: ResponseInit) => Response;
  /** A network error: status 0, no body, and immutable headers. */
  error: () => Response;
};

/**
 * Fetch `input` with `init`, as `new Request(input, init)` describes the request. A redirect follows up to 20 times,
 * unless `redirect` is `manual` or `error`. A network failure rejects with a `TypeError("fetch failed")` whose `cause`
 * is the error of Node, such as `connect ECONNREFUSED 127.0.0.1:8080` with its `code`, `errno`, and `syscall`. An abort before the response rejects with the reason of the signal. An abort after it errors the
 * body with the reason. The runtime sends `accept-encoding: identity` unless the request sets it, and it decodes no content
 * encoding. `fetch` sets no deadline: use `AbortSignal.timeout`.
 */
declare function fetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response>;
