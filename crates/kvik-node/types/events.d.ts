/**
 * `EventEmitter` of Node, and the helpers of `node:events`. `EventEmitter` is a function, as in Node: a class of a
 * CommonJS package can call it with `EventEmitter.call(this)`. An `"error"` event with no listener throws its error,
 * or `ERR_UNHANDLED_ERROR` for a value that is no `Error`. More listeners of one name than the maximum write one
 * `MaxListenersExceededWarning`.
 */
declare module "node:events" {
  type Name = string | symbol;
  // biome-ignore lint/suspicious/noExplicitAny: a listener takes the arguments of its event, as in the types of Node.
  type Listener = (...args: any[]) => void;

  export interface EventEmitter {
    addListener: (name: Name, listener: Listener) => this;
    on: (name: Name, listener: Listener) => this;
    once: (name: Name, listener: Listener) => this;
    prependListener: (name: Name, listener: Listener) => this;
    prependOnceListener: (name: Name, listener: Listener) => this;
    removeListener: (name: Name, listener: Listener) => this;
    off: (name: Name, listener: Listener) => this;
    /** Remove the listeners of `name`, or of every name without one. */
    removeAllListeners: (name?: Name) => this;
    setMaxListeners: (n: number) => this;
    getMaxListeners: () => number;
    /** Call each listener of `name` with `args`, in order, and say whether there was any. */
    emit: (name: Name, ...args: unknown[]) => boolean;
    /** The listeners of `name`, without the wrappers of `once`. */
    listeners: (name: Name) => Listener[];
    /** The listeners of `name`, with the wrappers of `once`. */
    rawListeners: (name: Name) => Listener[];
    /** How many listeners `name` has, or how many of them are `listener`. */
    listenerCount: (name: Name, listener?: Listener) => number;
    eventNames: () => Name[];
  }

  interface EventEmitterConstructor {
    new (options?: object): EventEmitter;
    (options?: object): void;
    readonly prototype: EventEmitter;
    /** The maximum of listeners of one name of a new emitter: 10 at the start. */
    defaultMaxListeners: number;
    readonly errorMonitor: typeof errorMonitor;
    readonly EventEmitter: EventEmitterConstructor;
    readonly once: typeof once;
    readonly on: typeof on;
    readonly getEventListeners: typeof getEventListeners;
    readonly getMaxListeners: typeof getMaxListeners;
    readonly setMaxListeners: typeof setMaxListeners;
    readonly listenerCount: typeof listenerCount;
    readonly addAbortListener: typeof addAbortListener;
    readonly init: typeof init;
  }

  export const EventEmitter: EventEmitterConstructor;

  /** Set the fields of an emitter that a constructor of a CommonJS package made. */
  export function init(this: EventEmitter): void;

  /** 10: the first maximum of listeners. `EventEmitter.defaultMaxListeners` changes, and this stays. */
  export const defaultMaxListeners: number;

  /** The name of the listeners that see each `"error"` event first, also when it has no other listener. */
  export const errorMonitor: unique symbol;

  /**
   * The arguments of the next `name` event of `emitter`, or of the next event of an `EventTarget` as `[event]`. An
   * `"error"` event rejects, and so does an abort of `signal` with an `AbortError`.
   */
  export function once(
    emitter: EventEmitter | EventTarget,
    name: Name,
    options?: { signal?: AbortSignal },
  ): Promise<unknown[]>;

  /**
   * The arguments of each `name` event of `emitter`, in order, as an async iterator. An `"error"` event ends it with
   * the error, and so does an abort of `signal`; an event of `close` ends it.
   */
  export function on(
    emitter: EventEmitter | EventTarget,
    name: Name,
    options?: { signal?: AbortSignal; close?: readonly Name[] },
  ): AsyncIterableIterator<unknown[]> & AsyncDisposable;

  /** The listeners of `name` of an emitter or of an `EventTarget`. */
  export function getEventListeners(emitter: EventEmitter | EventTarget, name: Name): unknown[];

  /** The maximum of listeners of one name of an emitter or of an `EventTarget`. */
  export function getMaxListeners(emitter: EventEmitter | EventTarget): number;

  /** Set the maximum of listeners of each emitter or `EventTarget`, or the default of new emitters without one. */
  export function setMaxListeners(n?: number, ...emitters: (EventEmitter | EventTarget)[]): void;

  /** How many listeners `name` has on an emitter or an `EventTarget`. */
  export function listenerCount(emitter: EventEmitter | EventTarget, name: Name): number;

  /**
   * Call `listener` once when `signal` aborts, or soon when it is aborted already, until the result is disposed.
   */
  export function addAbortListener(signal: AbortSignal, listener: (event?: Event) => void): Disposable;

  export default EventEmitter;
}
