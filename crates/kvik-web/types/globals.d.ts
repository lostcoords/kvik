/** Web globals derived from kvik-web modules. */
declare var console: typeof import("kvik:internal/web/console").console;
declare var performance: typeof import("kvik:internal/web/globals").performance;
declare var Event: typeof import("kvik:internal/web/events").Event;
type Event = import("kvik:internal/web/events").Event;
declare var CustomEvent: typeof import("kvik:internal/web/events").CustomEvent;
type CustomEvent<T = unknown> = import("kvik:internal/web/events").CustomEvent<T>;
declare var EventTarget: typeof import("kvik:internal/web/events").EventTarget;
type EventTarget = import("kvik:internal/web/events").EventTarget;
declare var AbortSignal: typeof import("kvik:internal/web/events").AbortSignal;
type AbortSignal = import("kvik:internal/web/events").AbortSignal;
declare var AbortController: typeof import("kvik:internal/web/events").AbortController;
type AbortController = import("kvik:internal/web/events").AbortController;
declare var URL: typeof import("kvik:internal/web/url").URL;
type URL = import("kvik:internal/web/url").URL;
declare var URLSearchParams: typeof import("kvik:internal/web/url").URLSearchParams;
type URLSearchParams = import("kvik:internal/web/url").URLSearchParams;
declare var TextEncoder: typeof import("kvik:internal/web/encoding").TextEncoder;
type TextEncoder = import("kvik:internal/web/encoding").TextEncoder;
declare var TextDecoder: typeof import("kvik:internal/web/encoding").TextDecoder;
type TextDecoder = import("kvik:internal/web/encoding").TextDecoder;
declare var ReadableStream: typeof import("kvik:internal/web/streams").ReadableStream;
type ReadableStream<R = unknown> = import("kvik:internal/web/streams").ReadableStream<R>;
declare var ReadableStreamDefaultController: typeof import("kvik:internal/web/streams").ReadableStreamDefaultController;
type ReadableStreamDefaultController<R = unknown> =
  import("kvik:internal/web/streams").ReadableStreamDefaultController<R>;
declare var ReadableStreamDefaultReader: typeof import("kvik:internal/web/streams").ReadableStreamDefaultReader;
type ReadableStreamDefaultReader<R = unknown> = import("kvik:internal/web/streams").ReadableStreamDefaultReader<R>;

type EventInit = import("kvik:internal/web/events").EventInit;
type EventListener = import("kvik:internal/web/events").EventListener;
type EventListenerObject = import("kvik:internal/web/events").EventListenerObject;
type EventListenerOrEventListenerObject = import("kvik:internal/web/events").EventListenerOrEventListenerObject;
type EventListenerOptions = import("kvik:internal/web/events").EventListenerOptions;
type AddEventListenerOptions = import("kvik:internal/web/events").AddEventListenerOptions;
type CustomEventInit<T = unknown> = import("kvik:internal/web/events").CustomEventInit<T>;

type UnderlyingDefaultSource<R = unknown> = import("kvik:internal/web/streams").UnderlyingDefaultSource<R>;
type QueuingStrategy = import("kvik:internal/web/streams").QueuingStrategy;
type ReadableStreamReadResult<T> = import("kvik:internal/web/streams").ReadableStreamReadResult<T>;
type ReadableStreamAsyncIterator<T> = import("kvik:internal/web/streams").ReadableStreamAsyncIterator<T>;
