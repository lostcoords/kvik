// The globals of the web that crates/kvik-web/modules/internal/web/globals.ts installs.

/** The clock of the runtime. */
declare var performance: {
  /** The epoch time of the start of the runtime, in milliseconds. */
  readonly timeOrigin: number;
  /** The milliseconds since `timeOrigin`, with fractions, on a clock that never goes back. */
  readonly now: () => number;
  readonly toJSON: () => { readonly timeOrigin: number };
};

/**
 * The entries of a script, each one a line for the console function of the host. Each call formats `data` with `%s`, `%d`, `%i`, `%f`, `%o`, `%O`, `%c`, and `%%`.
 */
declare var console: {
  /** A debug entry, as `debug`. */
  log: (...data: unknown[]) => void;
  debug: (...data: unknown[]) => void;
  info: (...data: unknown[]) => void;
  warn: (...data: unknown[]) => void;
  error: (...data: unknown[]) => void;
  /** An error entry `Assertion failed` with `data` when `condition` is falsy. */
  assert: (condition?: unknown, ...data: unknown[]) => void;
  /** Clears nothing, because the entries have no screen. It closes each group. */
  clear: () => void;
  /** An info entry `label: n` with the number of calls for `label`. The default label is `default`. */
  count: (label?: string) => void;
  /** Start the count of `label` again. */
  countReset: (label?: string) => void;
  /** A debug entry with the object view of `item`. */
  dir: (item?: unknown, options?: unknown) => void;
  /** A debug entry, as `log`. */
  dirxml: (...data: unknown[]) => void;
  /** A debug entry with `data`, when there is some, and two more spaces before each later entry. */
  group: (...data: unknown[]) => void;
  /** As `group`, because the entries cannot collapse. */
  groupCollapsed: (...data: unknown[]) => void;
  /** Close the last group. */
  groupEnd: () => void;
  /** A debug entry with a text table of an array or an object: a row for each item, and only `properties` when given. */
  table: (tabularData?: unknown, properties?: readonly string[]) => void;
  /** Start the timer `label`. */
  time: (label?: string) => void;
  /** An info entry `label: 1.234ms` with the time since `time`, and `data`. */
  timeLog: (label?: string, ...data: unknown[]) => void;
  /** As `timeLog`, and stop the timer. */
  timeEnd: (label?: string) => void;
  /** An error entry `Trace` with `data` and the stack of the call. */
  trace: (...data: unknown[]) => void;
};

/** An encoder of text to UTF-8. */
declare class TextEncoder {
  constructor();
  readonly encoding: "utf-8";
  /** The UTF-8 bytes of `input`. A lone surrogate becomes U+FFFD. */
  encode(input?: string): Uint8Array;
}

/** A decoder of UTF-8 bytes to text. The runtime decodes UTF-8 only: another encoding label throws a `RangeError`. */
declare class TextDecoder {
  constructor(label?: string, options?: { fatal?: boolean | undefined; ignoreBOM?: boolean | undefined });
  readonly encoding: "utf-8";
  /** Whether an invalid sequence throws a `TypeError`. Otherwise it becomes U+FFFD. */
  readonly fatal: boolean;
  /** Keep a byte order mark at the start of the text. Otherwise the decode removes it. */
  readonly ignoreBOM: boolean;
  /**
   * The text of `input`. With `stream: true`, an incomplete sequence at the end waits for the next call. A detached
   * buffer has no bytes.
   */
  decode(input?: ArrayBuffer | SharedArrayBuffer | ArrayBufferView, options?: { stream?: boolean | undefined }): string;
}

/** A URL of the WHATWG URL Standard. Each setter parses its component. A refused value leaves the URL unchanged. */
declare class URL {
  /** The URL of `url` against `base`. A `url` or `base` that is not valid throws a `TypeError`. */
  constructor(url: string | URL, base?: string | URL);
  /** The URL of `url` against `base`, or `null` when either one is not valid. */
  static parse(url: string | URL, base?: string | URL): URL | null;
  /** Whether `url` against `base` is a valid URL. */
  static canParse(url: string | URL, base?: string | URL): boolean;
  /** The whole URL. A value that is not a valid URL throws a `TypeError`. */
  href: string;
  /** The serialized origin, for example `https://example.com:8080`, or the string `null` for an opaque origin. */
  readonly origin: string;
  /** The scheme and `:`, for example `https:`. */
  protocol: string;
  username: string;
  password: string;
  /** The host and the port, for example `example.com:8080`. */
  host: string;
  /** The host without the port. */
  hostname: string;
  /** The port, or an empty string for the default port of the scheme. */
  port: string;
  pathname: string;
  /** The query and its `?`, or an empty string for no query or an empty query. */
  search: string;
  /** The pairs of the query. A change of the pairs sets the query, and a change of the query sets the pairs. */
  readonly searchParams: URLSearchParams;
  /** The fragment and its `#`, or an empty string for no fragment or an empty fragment. */
  hash: string;
  toString(): string;
  toJSON(): string;
}

/** An iterator of the pairs of a `URLSearchParams`. It sees each change of the pairs. */
interface URLSearchParamsIterator<T> extends IteratorObject<T, BuiltinIteratorReturn, unknown> {
  [Symbol.iterator]: () => URLSearchParamsIterator<T>;
}

/** The name-value pairs of an `application/x-www-form-urlencoded` string, for example the query of a URL. */
declare class URLSearchParams {
  /**
   * The pairs of `init`: an iterable of pairs, the properties of an object, or a query string with an optional `?`.
   * A pair that does not have exactly two values throws a `TypeError`.
   */
  constructor(init?: Iterable<Iterable<string>> | Record<string, string> | string);
  /** The count of pairs. */
  readonly size: number;
  /** Add a pair at the end. */
  append(name: string, value: string): void;
  /** Remove each pair with `name`, and with `value` when it is given. */
  delete(name: string, value?: string): void;
  /** The value of the first pair with `name`, or `null`. */
  get(name: string): string | null;
  /** The values of the pairs with `name`, in order. */
  getAll(name: string): string[];
  /** Whether a pair has `name`, and `value` when it is given. */
  has(name: string, value?: string): boolean;
  /**
   * Give the first pair with `name` the value `value`, and remove the other pairs with `name`. Without a pair with
   * `name`, add a pair at the end.
   */
  set(name: string, value: string): void;
  /** Sort the pairs by name in UTF-16 code unit order. Pairs with equal names keep their order. */
  sort(): void;
  /** The `application/x-www-form-urlencoded` string of the pairs, without a `?`. */
  toString(): string;
  /** Call `callback` with the value, the name, and this object for each pair, in order. */
  forEach(callback: (value: string, name: string, parent: URLSearchParams) => void, thisArg?: unknown): void;
  entries(): URLSearchParamsIterator<[string, string]>;
  keys(): URLSearchParamsIterator<string>;
  values(): URLSearchParamsIterator<string>;
  [Symbol.iterator](): URLSearchParamsIterator<[string, string]>;
}

/** The source of the chunks of a `ReadableStream`. Each method runs with the source as `this`. */
interface UnderlyingDefaultSource<R = unknown> {
  /** Run once at the start. The first pull waits for the promise of the result. A rejection errors the stream. */
  start?: (controller: ReadableStreamDefaultController<R>) => unknown;
  /** Run when the queue has space or a read waits, at most one at a time. Return a promise to wait. */
  pull?: (controller: ReadableStreamDefaultController<R>) => unknown;
  /** Run when the consumer cancels a stream that is not closed or errored. */
  cancel?: (reason: unknown) => unknown;
  /** The runtime has no byte streams, so leave out the type. */
  type?: undefined;
}

/** The count of queued chunks at which a stream stops its pulls. */
interface QueuingStrategy {
  /** The default is 1. */
  highWaterMark?: number;
}

/** The result of a read: a chunk, or `done` after the last chunk. */
type ReadableStreamReadResult<T> = { done: false; value: T } | { done: true; value: undefined };

/** An async iterator of stream chunks. An early loop exit cancels the stream. */
interface ReadableStreamAsyncIterator<T> extends AsyncIteratorObject<T, undefined, unknown> {
  [Symbol.asyncIterator]: () => ReadableStreamAsyncIterator<T>;
}

/**
 * A stream of chunks of the Streams Standard. The runtime has default streams only: no byte stream, no BYOB reader, no
 * `tee`, no pipe, and no `ReadableStream.from`.
 */
declare class ReadableStream<R = unknown> {
  /** A `start` that throws makes the constructor throw. A `start` or `pull` that rejects errors the stream. */
  constructor(underlyingSource?: UnderlyingDefaultSource<R>, strategy?: QueuingStrategy);
  /** Whether a reader holds the stream. */
  readonly locked: boolean;
  /** Cancel the stream with `reason`. A locked stream rejects with a `TypeError`. */
  cancel(reason?: unknown): Promise<undefined>;
  /** A reader that holds the stream until `releaseLock`. A locked stream throws a `TypeError`. */
  getReader(): ReadableStreamDefaultReader<R>;
  /** An async iterator of chunks. Iteration holds the stream. An early loop exit cancels the stream. */
  values(): ReadableStreamAsyncIterator<R>;
  [Symbol.asyncIterator](): ReadableStreamAsyncIterator<R>;
}

/** The controller that a `ReadableStream` gives to its source. It has no public constructor. */
declare class ReadableStreamDefaultController<R = unknown> {
  private constructor();
  /** Close the stream after the queued chunks. A closed or errored stream, or a second close, throws a `TypeError`. */
  close(): void;
  /** Give `chunk` to a waiting read, or add it to the queue. After a close or an error, it throws a `TypeError`. */
  enqueue(chunk?: R): void;
  /** Error the stream with `error`. Each waiting read rejects with `error`. */
  error(error?: unknown): void;
}

/** A reader that holds a `ReadableStream`. */
declare class ReadableStreamDefaultReader<R = unknown> {
  /** A locked stream throws a `TypeError`. */
  constructor(stream: ReadableStream<R>);
  /** The next chunk, or `done` after the last chunk. An errored stream rejects with its error. */
  read(): Promise<ReadableStreamReadResult<R>>;
  /** Release the stream. Each waiting read rejects with a `TypeError`. */
  releaseLock(): void;
  /** Cancel the stream with `reason`. */
  cancel(reason?: unknown): Promise<undefined>;
}

/** The flags of a new event. Each flag is `false` when it is missing. */
interface EventInit {
  bubbles?: boolean | undefined;
  cancelable?: boolean | undefined;
}

/** The flags of a new custom event, and its `detail`. */
interface CustomEventInit<T = unknown> extends EventInit {
  detail?: T | undefined;
}

/** An event that an `EventTarget` dispatches to its listeners. */
declare class Event {
  constructor(type: string, eventInit?: EventInit);
  readonly type: string;
  /** The target of the last dispatch, or `null` before the first dispatch. */
  readonly target: EventTarget | null;
  /** The target whose listeners run now, or `null` outside a dispatch. */
  readonly currentTarget: EventTarget | null;
  readonly bubbles: boolean;
  readonly cancelable: boolean;
  /** Whether a listener called `preventDefault` on a cancelable event. */
  readonly defaultPrevented: boolean;
  /** `true` for an event that the runtime dispatches, for example the `abort` event of a signal. */
  readonly isTrusted: boolean;
  /** Stop a dispatch of this event that has not started. A target has no tree, so a call in a dispatch does nothing. */
  stopPropagation(): void;
  /** Stop the dispatch after this listener. */
  stopImmediatePropagation(): void;
  /** Cancel a cancelable event. */
  preventDefault(): void;
}

/** An event with a `detail` value. */
declare class CustomEvent<T = unknown> extends Event {
  constructor(type: string, eventInit?: CustomEventInit<T>);
  /** The `detail` of the init, or `null`. */
  readonly detail: T | null;
}

/** A listener function. Its `this` is the target. */
type EventListener = (this: EventTarget, event: Event) => void;

/** A listener object. Each call reads `handleEvent` again, and its `this` is the object. */
interface EventListenerObject {
  handleEvent: (this: EventListenerObject, event: Event) => void;
}

type EventListenerOrEventListenerObject = EventListener | EventListenerObject;

interface EventListenerOptions {
  /** Ignored: a target has no tree, so it has no capture pass. A boolean option is ignored the same way. */
  capture?: boolean | undefined;
}

interface AddEventListenerOptions extends EventListenerOptions {
  /** Remove the listener before its first call. */
  once?: boolean | undefined;
  /** Remove the listener when this signal aborts. An aborted signal adds no listener. */
  signal?: AbortSignal | undefined;
}

/** A target of events. A dispatch is synchronous: each listener runs before `dispatchEvent` returns. */
declare class EventTarget {
  constructor();
  /**
   * Add `callback` for events of `type`. A second add with the same type and callback does nothing, whatever its options. A throw of a
   * listener goes to `reportError`, and the next listener runs.
   */
  addEventListener(
    type: string,
    callback: EventListenerOrEventListenerObject | null,
    options?: boolean | AddEventListenerOptions,
  ): void;
  /** Remove the listener with this type and callback. */
  removeEventListener(
    type: string,
    callback: EventListenerOrEventListenerObject | null,
    options?: boolean | EventListenerOptions,
  ): void;
  /**
   * Dispatch `event` to the listeners. Returns `false` when a listener canceled it. An event in a dispatch throws a
   * `DOMException` named `InvalidStateError`.
   */
  dispatchEvent(event: Event): boolean;
}

/** The state of one abort. Its owner aborts it: an `AbortController`, a static method, or the runtime. */
interface AbortSignal extends EventTarget {
  readonly aborted: boolean;
  /** `undefined` before the abort. After it, the value that the abort gave, or a `DOMException` named `AbortError`. */
  readonly reason: unknown;
  /** Throw `reason` when the signal has aborted. */
  throwIfAborted: (this: AbortSignal) => void;
  /** One handler of the `abort` event. A handler that a script sets after the abort does not run. */
  onabort: ((this: AbortSignal, event: Event) => unknown) | null;
}

declare var AbortSignal: {
  readonly prototype: AbortSignal;
  /** A signal that has aborted with `reason`. `undefined` gives a `DOMException` named `AbortError`. */
  abort: (reason?: unknown) => AbortSignal;
  /** A signal that aborts with the reason of the first of `signals` that aborts. */
  any: (signals: Iterable<AbortSignal>) => AbortSignal;
  /**
   * A signal that aborts with a `DOMException` named `TimeoutError` after `milliseconds`. The fraction is dropped.
   * A value that is not finite or not in 0..2^53-1 throws a `TypeError`.
   */
  timeout: (milliseconds: number) => AbortSignal;
};

/** The owner of one signal. Give `signal` to the work, and call `abort` to stop the work. */
declare class AbortController {
  constructor();
  /** Each read gives the same signal. */
  readonly signal: AbortSignal;
  /** Abort the signal with `reason`, once. `undefined` gives a `DOMException` named `AbortError`. */
  abort(reason?: unknown): void;
}
