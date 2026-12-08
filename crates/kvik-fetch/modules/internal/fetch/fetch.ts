/**
 * The web classes `Request` and `Response` of the Fetch Standard, their body methods, and `fetch`, with the errors of
 * Node. A body comes from a string, bytes, a `URLSearchParams`, or a `ReadableStream`. The runtime has no `Blob`, no
 * `FormData`, and no `clone`. `kvik:internal/web` installs the globals.
 */

import { Headers, headerList, headersOf, isHeaders, isToken } from "kvik:internal/fetch/headers";
import { type HttpBody, httpClose, httpHead, httpRead, httpSend } from "kvik:internal/fetch/native";
import { TextDecoder, TextEncoder } from "kvik:internal/web/encoding";
import { AbortController, AbortSignal, addAbortStep } from "kvik:internal/web/events";
import { isDisturbed, isReadableStream, ReadableStream, readAll } from "kvik:internal/web/streams";
import { invalidUrl, queryOf, URL } from "kvik:internal/web/url";
import { byteString, bytesOf, dictionary, illegalInvocation, usvString, webClass } from "kvik:internal/web/webidl";

export type RequestRedirect = "follow" | "error" | "manual";
export type ResponseType = "default" | "basic" | "cors" | "error" | "opaque" | "opaqueredirect";
export type HeadersInit = Headers | Iterable<readonly [string, string]> | Record<string, string>;
export type BodyInit = string | ArrayBufferLike | ArrayBufferView | URLSearchParams | ReadableStream<Uint8Array>;
export type RequestInfo = Request | URL | string;
export interface RequestInit {
  method?: string;
  headers?: HeadersInit;
  body?: BodyInit | null;
  redirect?: RequestRedirect;
  signal?: AbortSignal | null;
  duplex?: "half";
}
export type Body = Pick<Response, "body" | "bodyUsed" | "arrayBuffer" | "bytes" | "json" | "text">;

export interface ResponseInit {
  status?: number;
  statusText?: string;
  headers?: HeadersInit;
}

interface BodyState {
  /** The stream of the body, or `null` for no body. */
  readonly stream: ReadableStream<Uint8Array> | null;
  /** The bytes of a body from a string, bytes, or a `URLSearchParams`, or `null` for a stream body. */
  readonly bytes: Uint8Array | null;
  /** A new `Request` took the body. */
  taken: boolean;
}

/** The body, and the `content-type` that the source of the body gives. */
interface ExtractedBody {
  readonly body: BodyState;
  readonly contentType: string | null;
}

function noBody(): BodyState {
  return { stream: null, bytes: null, taken: false };
}

/** A stream that gives `bytes` as one chunk when they are not empty, and closes. */
function streamOf(bytes: Uint8Array): ReadableStream<Uint8Array> {
  return new ReadableStream<Uint8Array>({
    start(controller: ReadableStreamDefaultController<Uint8Array>) {
      if (bytes.length > 0) controller.enqueue(bytes);
      controller.close();
    },
  });
}

function byteBody(bytes: Uint8Array, contentType: string | null): ExtractedBody {
  return { body: { stream: streamOf(bytes), bytes, taken: false }, contentType };
}

/** The body of `init`, a Web IDL `BodyInit`. The constructors check that a stream is not locked or disturbed. */
function extractBody(init: unknown): ExtractedBody {
  if (isReadableStream(init)) {
    return { body: { stream: init as ReadableStream<Uint8Array>, bytes: null, taken: false }, contentType: null };
  }
  const query = queryOf(init);
  if (query !== undefined) {
    return byteBody(new TextEncoder().encode(query), "application/x-www-form-urlencoded;charset=UTF-8");
  }
  if (ArrayBuffer.isView(init) || init instanceof ArrayBuffer || init instanceof SharedArrayBuffer) {
    return byteBody(new Uint8Array(bytesOf(init, "the body")), null);
  }
  return byteBody(new TextEncoder().encode(usvString(init)), "text/plain;charset=UTF-8");
}

function bodyUsed(body: BodyState): boolean {
  return body.stream !== null && (body.taken || isDisturbed(body.stream));
}

/** All the bytes of `body`. A used or locked body, or a chunk that is no `Uint8Array`, rejects with a `TypeError`. */
async function consume(body: BodyState): Promise<Uint8Array> {
  const stream = body.stream;
  if (stream === null) return new Uint8Array(0);
  if (bodyUsed(body) || stream.locked) throw new TypeError("Body is unusable: Body has already been read");
  return readAll(stream);
}

/** Give `type` the members of the Web IDL mixin `Body`. `bodyOf` throws a `TypeError` for a value of another class. */
function includeBody(type: { readonly prototype: object }, bodyOf: (target: unknown) => BodyState): void {
  const members: PropertyDescriptorMap = {
    body: {
      get(this: unknown): ReadableStream<Uint8Array> | null {
        return bodyOf(this).stream;
      },
    },
    bodyUsed: {
      get(this: unknown): boolean {
        return bodyUsed(bodyOf(this));
      },
    },
    arrayBuffer: {
      async value(this: unknown): Promise<ArrayBuffer> {
        return (await consume(bodyOf(this))).buffer as ArrayBuffer;
      },
    },
    bytes: {
      async value(this: unknown): Promise<Uint8Array> {
        return consume(bodyOf(this));
      },
    },
    json: {
      async value(this: unknown): Promise<unknown> {
        return JSON.parse(new TextDecoder().decode(await consume(bodyOf(this))));
      },
    },
    text: {
      async value(this: unknown): Promise<string> {
        return new TextDecoder().decode(await consume(bodyOf(this)));
      },
    },
  };
  for (const [key, descriptor] of Object.entries(members)) {
    const writable = "value" in descriptor ? { writable: true } : {};
    Object.defineProperty(type.prototype, key, { ...descriptor, ...writable, enumerable: true, configurable: true });
  }
}

/** Add the `content-type` of an extracted body when `headers` has none. */
function addContentType(headers: Headers, contentType: string | null): void {
  if (contentType !== null && !headers.has("content-type")) headers.append("content-type", contentType);
}

interface RequestState {
  readonly method: string;
  readonly url: string;
  readonly headers: Headers;
  readonly redirect: RequestRedirect;
  readonly signal: AbortSignal;
  readonly body: BodyState;
}

const requests = new WeakMap<Request, RequestState>();

function requestState(value: unknown): RequestState {
  const state = requests.get(value as Request);
  if (state === undefined) throw illegalInvocation();
  return state;
}

/** The methods that the Fetch Standard writes in upper case, whatever case the caller gives. */
const NORMALIZED_METHODS = ["DELETE", "GET", "HEAD", "OPTIONS", "POST", "PUT"];

/** The methods that the Fetch Standard forbids. */
const FORBIDDEN_METHODS = ["CONNECT", "TRACE", "TRACK"];

function methodOf(value: unknown): string {
  const method = byteString(value);
  if (!isToken(method)) throw new TypeError(`'${method}' is not a valid HTTP method.`);
  const upper = method.toUpperCase();
  if (FORBIDDEN_METHODS.includes(upper)) throw new TypeError(`'${method}' HTTP method is unsupported.`);
  return NORMALIZED_METHODS.includes(upper) ? upper : method;
}

/** Convert the init of a `Request` or a `Response` as undici does: `undefined` and `null` are empty. */
function initOf(value: unknown): Readonly<Record<string, unknown>> {
  if (value !== undefined && value !== null && typeof value !== "object" && typeof value !== "function") {
    throw new TypeError(`undefined: Expected ${String(value)} to be one of: Null, Undefined, Object.`);
  }
  return dictionary(value, "the init");
}

/** Check the member of an init that is a Web IDL enumeration, as undici does. */
function checkEnum(value: unknown, allowed: readonly string[]): void {
  if (value !== undefined && !allowed.includes(`${value as string}`)) {
    throw new TypeError(`undefined: ${String(value)} is not an accepted type. Expected one of ${allowed.join(", ")}.`);
  }
}

/** Convert the members of the init of a `Request` in the order of their names, as Web IDL does. */
function requestInitOf(value: unknown): Readonly<Record<string, unknown>> {
  const init = initOf(value);
  checkEnum(init.cache, ["default", "no-store", "reload", "no-cache", "force-cache", "only-if-cached"]);
  checkEnum(init.credentials, ["omit", "same-origin", "include"]);
  checkEnum(init.duplex, ["half"]);
  checkEnum(init.mode, ["navigate", "same-origin", "no-cors", "cors"]);
  checkEnum(init.redirect, ["follow", "manual", "error"]);
  const signal = init.signal;
  if (signal !== undefined && signal !== null && !(signal instanceof AbortSignal)) {
    throw new TypeError(`RequestInit: Expected signal ("${String(signal)}") to be an instance of AbortSignal.`);
  }
  return init;
}

/**
 * The body of a new request: the extracted body of the init, else the body of the base request, which the new request
 * takes. A stream needs `duplex: "half"`, and a locked or used one throws a `TypeError`.
 */
function requestBodyOf(
  extracted: ExtractedBody | undefined,
  base: BodyState | undefined,
  duplex: unknown,
  headers: Headers,
): BodyState {
  if (extracted !== undefined) {
    const stream = extracted.body.bytes === null ? extracted.body.stream : null;
    if (stream !== null && (stream.locked || isDisturbed(stream))) {
      throw new TypeError("Response body object should not be disturbed or locked");
    }
    if (stream !== null && duplex !== "half") {
      throw new TypeError("RequestInit: duplex option is required when sending a body.");
    }
    addContentType(headers, extracted.contentType);
    return extracted.body;
  }
  if (base === undefined || base.stream === null) return noBody();
  if (bodyUsed(base) || base.stream.locked) {
    throw new TypeError("Cannot construct a Request with a Request object that has already been used.");
  }
  base.taken = true;
  return base.bytes === null ? { stream: base.stream, bytes: null, taken: false } : byteBody(base.bytes, null).body;
}

export class Request {
  constructor(inputValue: string | URL | Request, initValue?: RequestInit) {
    // External: Web IDL converts the input first, then the members of the init in the order of their names.
    const base = requests.get(inputValue as Request);
    const input = base === undefined ? usvString(inputValue) : undefined;
    const init = requestInitOf(initValue);
    const initBody = init.body;
    const extracted = initBody === undefined || initBody === null ? undefined : extractBody(initBody);
    const initHeaders =
      init.headers === undefined
        ? undefined
        : isHeaders(init.headers)
          ? headersOf(headerList(init.headers), false)
          : new Headers(init.headers);
    const method = init.method === undefined ? (base?.method ?? "GET") : methodOf(init.method);
    const redirect =
      init.redirect === undefined ? (base?.redirect ?? "follow") : (`${init.redirect as string}` as RequestRedirect);
    const parent =
      init.signal === undefined ? base?.signal : init.signal === null ? undefined : (init.signal as AbortSignal);

    let url: string;
    if (input === undefined) url = (base as RequestState).url;
    else {
      const parsed = URL.parse(input);
      if (parsed === null) throw new TypeError(`Failed to parse URL from ${input}`, { cause: invalidUrl(input) });
      if (parsed.username !== "" || parsed.password !== "") {
        throw new TypeError(`Request cannot be constructed from a URL that includes credentials: ${input}`);
      }
      url = parsed.href;
    }

    const headers = initHeaders ?? (base === undefined ? new Headers() : headersOf(headerList(base.headers), false));
    const baseBody = base?.body;
    if ((extracted !== undefined || baseBody?.stream != null) && (method === "GET" || method === "HEAD")) {
      throw new TypeError("Request with GET/HEAD method cannot have body.");
    }
    const body = requestBodyOf(extracted, baseBody, init.duplex, headers);

    const signal = parent === undefined ? new AbortController().signal : AbortSignal.any([parent]);
    requests.set(this, { method, url, headers, redirect, signal, body });
  }

  get method(): string {
    return requestState(this).method;
  }

  get url(): string {
    return requestState(this).url;
  }

  get headers(): Headers {
    return requestState(this).headers;
  }

  get redirect(): RequestRedirect {
    return requestState(this).redirect;
  }

  get signal(): AbortSignal {
    return requestState(this).signal;
  }

  get duplex(): "half" {
    requestState(this);
    return "half";
  }

  declare readonly body: ReadableStream<Uint8Array> | null;
  declare readonly bodyUsed: boolean;
  declare arrayBuffer: () => Promise<ArrayBuffer>;
  declare bytes: () => Promise<Uint8Array>;
  declare json: () => Promise<unknown>;
  declare text: () => Promise<string>;
}

interface ResponseState {
  /** `basic` for a fetched response, `error` for `Response.error()`, else `default`. */
  readonly type: ResponseType;
  readonly url: string;
  readonly redirected: boolean;
  readonly status: number;
  readonly statusText: string;
  readonly headers: Headers;
  readonly body: BodyState;
}

const responses = new WeakMap<Response, ResponseState>();

function responseState(value: unknown): ResponseState {
  const state = responses.get(value as Response);
  if (state === undefined) throw illegalInvocation();
  return state;
}

/** The statuses that a response with a body cannot have. */
const NULL_BODY_STATUSES = [101, 103, 204, 205, 304];

/** The statuses that redirect a fetch. */
const REDIRECT_STATUSES = [301, 302, 303, 307, 308];

/** A new `Response` with `state`, made without the constructor. */
function responseOf(state: ResponseState): Response {
  const response = Object.create(Response.prototype) as Response;
  responses.set(response, state);
  return response;
}

/** The state of a `Response` of `body` and `init`, as the constructor and `Response.json` make it. */
function initialize(body: ExtractedBody | null, init: unknown): ResponseState {
  const fields = initOf(init);
  const headers = fields.headers === undefined ? new Headers() : new Headers(fields.headers);
  const status = fields.status === undefined ? 200 : Number(fields.status);
  const statusText = fields.statusText === undefined ? "" : byteString(fields.statusText);
  if (!Number.isInteger(status) || status < 200 || status > 599)
    throw new RangeError('init["status"] must be in the range of 200 to 599, inclusive.');
  if (!/^[\t\x20-\x7e\x80-\xff]*$/.test(statusText)) throw new TypeError("Invalid statusText");
  if (body !== null) {
    if (NULL_BODY_STATUSES.includes(status))
      throw new TypeError(`Response constructor: Invalid response status code ${status}`);
    addContentType(headers, body.contentType);
  }
  return {
    type: "default",
    url: "",
    redirected: false,
    status,
    statusText,
    headers,
    body: body === null ? noBody() : body.body,
  };
}

export class Response {
  constructor(body: unknown = null, init?: ResponseInit) {
    const extracted = body === null ? null : extractBody(body);
    const stream = extracted?.body.bytes === null ? extracted.body.stream : null;
    if (stream !== null && stream !== undefined && (stream.locked || isDisturbed(stream))) {
      throw new TypeError("Response body object should not be disturbed or locked");
    }
    responses.set(this, initialize(extracted, init));
  }

  /** A response with the JSON text of `data`. It adds `application/json` when `init` has no `content-type`. */
  static json(data: unknown, init?: ResponseInit): Response {
    const text: string | undefined = JSON.stringify(data);
    if (text === undefined) throw new TypeError("Value is not JSON serializable");
    return responseOf(initialize(byteBody(new TextEncoder().encode(text), "application/json"), init));
  }

  /** A network error: status 0, no body, and immutable empty headers. */
  static error(): Response {
    return responseOf({
      type: "error",
      url: "",
      redirected: false,
      status: 0,
      statusText: "",
      headers: headersOf([], true),
      body: noBody(),
    });
  }

  get type(): ResponseType {
    return responseState(this).type;
  }

  get url(): string {
    return responseState(this).url;
  }

  get redirected(): boolean {
    return responseState(this).redirected;
  }

  get status(): number {
    return responseState(this).status;
  }

  /** Whether the status is in the range 200 to 299. */
  get ok(): boolean {
    const status = responseState(this).status;
    return status >= 200 && status <= 299;
  }

  get statusText(): string {
    return responseState(this).statusText;
  }

  get headers(): Headers {
    return responseState(this).headers;
  }

  declare readonly body: ReadableStream<Uint8Array> | null;
  declare readonly bodyUsed: boolean;
  declare arrayBuffer: () => Promise<ArrayBuffer>;
  declare bytes: () => Promise<Uint8Array>;
  declare json: () => Promise<unknown>;
  declare text: () => Promise<string>;
}

/** The headers that a redirect removes with the body of the request. */
const BODY_HEADERS = ["content-encoding", "content-language", "content-length", "content-location", "content-type"];

/** The most redirects of one fetch, as the Fetch Standard counts them. */
const MOST_REDIRECTS = 20;

/** The `TypeError` of a network failure, as Node gives it: `fetch failed`, with the failure as its cause. */
function networkError(cause: unknown): TypeError {
  return new TypeError("fetch failed", { cause });
}

/** The `TypeError` of a network failure that Node names with `text` only. */
const networkFailure = (text: string): TypeError => networkError(new Error(text));

/**
 * The error of a step of a fetch that failed: the reason of an aborted signal, or the `TypeError` of the failure. A
 * native gives each address that refused a connection, which becomes one error or an `AggregateError`, as `node:net`
 * gives them.
 */
function requestFailure(signal: AbortSignal, error: unknown): unknown {
  if (signal.aborted) return signal.reason;
  if (!Array.isArray(error)) return networkError(error);
  const first = error[0] as { readonly code?: unknown };
  return networkError(error.length === 1 ? first : Object.assign(new AggregateError(error, ""), { code: first.code }));
}

/** The ports that the Fetch Standard blocks. */
const BAD_PORTS = new Set([
  1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102, 103, 104, 109, 110,
  111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465, 512, 513, 514, 515, 526, 530, 531, 532,
  540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993, 995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061,
  6000, 6566, 6665, 6666, 6667, 6668, 6669, 6679, 6697, 10_080,
]);

/** The network failure of a URL that `fetch` does not send over HTTP: another scheme, or a blocked port. */
function unsendable(url: URL): TypeError | undefined {
  switch (url.protocol) {
    case "http:":
    case "https:":
      return url.port !== "" && BAD_PORTS.has(Number(url.port)) ? networkFailure("bad port") : undefined;
    case "about:":
      return networkFailure("about scheme is not supported");
    case "file:":
      return networkFailure("not implemented... yet...");
    default:
      return networkFailure("unknown scheme");
  }
}

/**
 * The response of a `data:` URL, as the data URL processor of the Fetch Standard reads it: the media type, else
 * `text/plain;charset=US-ASCII`, and the bytes of the percent-encoded or base64 data.
 */
function dataResponse(url: URL): Response {
  const text = url.href.slice("data:".length).replace(/#.*$/, "");
  const comma = text.indexOf(",");
  if (comma === -1) throw networkFailure("failed to fetch the data URL");
  let type = text.slice(0, comma).trim();
  let data = decodeURIComponent(text.slice(comma + 1).replace(/%(?![0-9a-fA-F]{2})/g, "%25"));
  const base64 = /;\s*base64\s*$/i.exec(type);
  let bytes: Uint8Array;
  if (base64 !== null) {
    type = type.slice(0, base64.index);
    data = data.replace(/[\t\n\f\r ]/g, "");
    try {
      bytes = Uint8Array.from(atob(data), (character) => character.charCodeAt(0));
    } catch {
      throw networkFailure("failed to fetch the data URL");
    }
  } else bytes = Uint8Array.from(data, (character) => character.charCodeAt(0) & 0xff);
  if (type.startsWith(";")) type = `text/plain${type}`;
  if (!/^[^\s/;]+\/[^\s/;]+/.test(type)) type = "text/plain;charset=US-ASCII";
  return responseOf({
    type: "basic",
    url: url.href,
    redirected: false,
    status: 200,
    statusText: "OK",
    headers: headersOf([["content-type", type]], true),
    body: byteBody(bytes, null).body,
  });
}

/** The bytes of a stream body, read in full before the send. An abort of `signal` rejects with its reason. */
function bodyBytes(body: BodyState, signal: AbortSignal): Promise<Uint8Array> {
  return new Promise<Uint8Array>((resolve, reject) => {
    const remove = addAbortStep(signal, () => reject(signal.reason));
    consume(body).then(resolve, reject).finally(remove);
  });
}

/** `url` without its fragment, as the URL of a response is. */
function withoutFragment(url: string): string {
  const parsed = new URL(url);
  parsed.hash = "";
  return parsed.href;
}

/** The parts of a fetched body that an abort reaches: the native body and the controller. */
interface BodyWork {
  readonly native: HttpBody;
  controller: ReadableStreamDefaultController<Uint8Array> | undefined;
}

/** Remove the abort step of a body that the collector freed. */
const freedBodies = new FinalizationRegistry<() => void>((remove) => remove());

/**
 * The stream of a fetched body. Each read pulls one chunk from the connection. An abort of
 * `signal` stops the read, closes the body, and errors the stream with the reason. A cancel stops the read and closes
 * the body.
 */
function bodyStream(native: HttpBody, signal: AbortSignal): ReadableStream<Uint8Array> {
  const work: BodyWork = { native, controller: undefined };
  const weak = new WeakRef(work);
  const remove = addAbortStep(signal, () => {
    const held = weak.deref();
    if (held === undefined) return;
    httpClose(held.native);
    held.controller?.error(signal.reason);
  });
  // External: QuickJS keeps an unregister token alive, so the token is its own object and not the body.
  const token = {};
  freedBodies.register(work, remove, token);
  const end = (): void => {
    freedBodies.unregister(token);
    remove();
  };
  return new ReadableStream<Uint8Array>(
    {
      start(start: ReadableStreamDefaultController<Uint8Array>) {
        work.controller = start;
      },
      async pull(pull: ReadableStreamDefaultController<Uint8Array>) {
        let chunk: Uint8Array | undefined;
        try {
          chunk = await httpRead(work.native);
        } catch (error) {
          end();
          throw signal.aborted ? signal.reason : new TypeError("terminated", { cause: error });
        }
        if (chunk !== undefined) pull.enqueue(chunk);
        else {
          end();
          pull.close();
        }
      },
      cancel() {
        end();
        httpClose(work.native);
      },
    },
    { highWaterMark: 0 },
  );
}

/** The response of `head` for the last request of a fetch. */
interface HttpHead {
  readonly status: number;
  readonly statusText: string;
  readonly headers: [name: string, value: string][];
  readonly body: HttpBody;
}

/** Turn the flat native head into the response head used by fetch. */
function headOf(body: HttpBody, flat: [status: number, statusText: string, ...headers: string[]]): HttpHead {
  const headers: [string, string][] = [];
  for (let index = 2; index < flat.length; index += 2) {
    headers.push([flat[index] as string, flat[index + 1] as string]);
  }
  return { status: flat[0], statusText: flat[1], headers, body };
}

/** The response of `head` for the last request of a fetch. */
function fetchedResponse(
  head: HttpHead,
  method: string,
  url: string,
  redirected: boolean,
  signal: AbortSignal,
): Response {
  const empty = method === "HEAD" || NULL_BODY_STATUSES.includes(head.status);
  if (empty) httpClose(head.body);
  return responseOf({
    type: "basic",
    url: withoutFragment(url),
    redirected,
    status: head.status,
    statusText: head.statusText,
    headers: headersOf(head.headers, true),
    body: empty ? noBody() : { stream: bodyStream(head.body, signal), bytes: null, taken: false },
  });
}

/**
 * Fetch `input` with `init`, as `new Request(input, init)` describes it. A network failure rejects with a `TypeError`
 * whose cause names the failure, and an abort rejects with the reason of the signal.
 */
export async function fetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
  const state = requestState(new Request(input, init));
  const signal = state.signal;
  let method = state.method;
  let url = new URL(state.url);
  let headers = headerList(state.headers).map(([name, value]): [string, string] => [name, value]);
  let body = state.body.bytes;
  if (!state.headers.has("accept")) headers.push(["accept", "*/*"]);
  if (!state.headers.has("accept-encoding")) headers.push(["accept-encoding", "identity"]);
  let redirected = false;
  for (let redirects = 0; ; redirects++) {
    let head: HttpHead;
    let native: HttpBody;
    if (url.protocol === "data:") {
      signal.throwIfAborted();
      return dataResponse(url);
    }
    const refused = unsendable(url);
    if (refused !== undefined) throw signal.aborted ? signal.reason : refused;
    try {
      signal.throwIfAborted();
      body ??= state.body.stream === null ? new Uint8Array(0) : await bodyBytes(state.body, signal);
      native = httpSend(method, url.href, headers, body);
      const remove = addAbortStep(signal, () => httpClose(native));
      try {
        head = headOf(native, await httpHead(native));
      } finally {
        remove();
      }
    } catch (error) {
      throw requestFailure(signal, error);
    }
    if (!REDIRECT_STATUSES.includes(head.status) || state.redirect === "manual") {
      return fetchedResponse(head, method, url.href, redirected, signal);
    }
    if (state.redirect === "error") {
      httpClose(head.body);
      throw networkFailure("unexpected redirect");
    }
    const locations = head.headers.filter((pair) => pair[0] === "location").map((pair) => pair[1]);
    if (locations.length === 0) return fetchedResponse(head, method, url.href, redirected, signal);
    httpClose(head.body);
    const location = locations.join(", ");
    const next = URL.parse(location, url);
    if (next === null) throw networkError(invalidUrl(location));
    if (next.protocol !== "http:" && next.protocol !== "https:")
      throw networkFailure("URL scheme must be a HTTP(S) scheme");
    if (redirects === MOST_REDIRECTS) throw networkFailure("redirect count exceeded");
    if (
      (head.status === 303 && method !== "GET" && method !== "HEAD") ||
      ((head.status === 301 || head.status === 302) && method === "POST")
    ) {
      method = "GET";
      body = new Uint8Array(0);
      headers = headers.filter((pair) => !BODY_HEADERS.includes(pair[0].toLowerCase()));
    }
    if (url.origin !== next.origin) {
      headers = headers.filter((pair) => pair[0].toLowerCase() !== "authorization");
    }
    url = next;
    redirected = true;
  }
}

webClass(Request, "Request");
webClass(Response, "Response");
includeBody(Request, (target) => requestState(target).body);
includeBody(Response, (target) => responseState(target).body);
