/**
 * The code of `node:events`: `EventEmitter`, `once`, `on`, `errorMonitor`, `getEventListeners`, `getMaxListeners`,
 * `setMaxListeners`, `listenerCount`, and `addAbortListener`. `EventEmitter` is
 * a function, as in Node, so a class of a CommonJS package can call it with `EventEmitter.call(this)`. The listeners
 * live in `_events`, which some packages read, and `once` and `removeAllListeners` go through `on` and
 * `removeListener`, which a stream overrides.
 */

import { abortError, coded, invalidArgType } from "kvik:internal/node/errors";
import { validateNumber, validateObject } from "kvik:internal/node/validators";
import { emitWarning } from "kvik:internal/node/warnings";
import { type EventListener, AbortSignal as Signal, targetListeners } from "kvik:internal/web/events";
import { inspect } from "kvik:internal/web/format";

type Name = string | symbol;
// biome-ignore lint/suspicious/noExplicitAny: Node EventEmitter listeners accept arbitrary parameter lists.
type Listener = ((...args: any[]) => unknown) & { listener?: Listener };

export interface EventEmitter {
  on: (event: Name, listener: Listener) => this;
  addListener: (event: Name, listener: Listener) => this;
  once: (event: Name, listener: Listener) => this;
  prependListener: (event: Name, listener: Listener) => this;
  prependOnceListener: (event: Name, listener: Listener) => this;
  off: (event: Name, listener: Listener) => this;
  removeListener: (event: Name, listener: Listener) => this;
  removeAllListeners: (event?: Name) => this;
  emit: (event: Name, ...args: unknown[]) => boolean;
  listeners: (event: Name) => Listener[];
  rawListeners: (event: Name) => Listener[];
  listenerCount: (event: Name, listener?: Listener) => number;
  eventNames: () => Name[];
  setMaxListeners: (n: number) => this;
  getMaxListeners: () => number;
}

/** A listener of `once`, which removes itself before it calls `listener`. */
interface OnceWrapper extends Listener {
  listener: Listener;
}

/** The fields of an emitter, which Node keeps on the object. */
interface Emitter extends EventEmitter {
  _events: Record<Name, Listener | Listener[] | undefined>;
  _eventsCount: number;
  _maxListeners: number | undefined;
}

export const errorMonitor: unique symbol = Symbol("events.errorMonitor");

/** The default of `EventEmitter.defaultMaxListeners`, as the namespace of Node gives it: it never changes. */
export const defaultMaxListeners = 10;

/** The maximum of listeners of one name of an emitter without its own. */
let maxListeners = defaultMaxListeners;

/** The lists of listeners that warned of too many listeners. A list that shrinks to one listener is a new list. */
const warned = new WeakSet<Listener[]>();

/** The maximum of listeners of each `EventTarget` that `setMaxListeners` set. */
const targetMaxima = new WeakMap<EventTarget, number>();

/** Throw `ERR_INVALID_ARG_TYPE` when `listener` is no function. */
function checkListener(listener: unknown): asserts listener is Listener {
  if (typeof listener !== "function") throw invalidArgType("listener", "of type function", listener);
}

/** Whether `value` is an `EventTarget`, as Node tells it: by `addEventListener`. */
function isTarget(value: unknown): value is EventTarget {
  return typeof (value as EventTarget | undefined)?.addEventListener === "function";
}

/** `value` as an emitter or a target, or a throw of `ERR_INVALID_ARG_TYPE`. */
function checkEmitter(value: unknown): Emitter | EventTarget {
  if (isTarget(value) || typeof (value as Emitter | undefined)?.on === "function") return value as Emitter;
  throw invalidArgType("emitter", "an instance of EventEmitter or EventTarget", value);
}

/** Set the fields of a new emitter, or of an emitter whose `_events` is the one of its prototype. */
export function init(this: EventEmitter): void {
  const emitter = this as Emitter;
  if (emitter._events === undefined || emitter._events === Object.getPrototypeOf(emitter)._events) {
    emitter._events = Object.create(null);
    emitter._eventsCount = 0;
  }
  emitter._maxListeners = emitter._maxListeners || undefined;
}

/** The function `EventEmitter` of Node: a constructor that a class of a CommonJS package also calls with `call`. */
function EventEmitter(this: Emitter, _options?: object): void {
  init.call(this);
}

/** Add `listener` for `name`, first with `prepend`, and warn once when the listeners pass the maximum. */
function add(emitter: Emitter, name: Name, listener: unknown, prepend: boolean): Emitter {
  checkListener(listener);
  let events = emitter._events;
  if (events === undefined) {
    init.call(emitter);
    events = emitter._events;
  } else if (events.newListener !== undefined) {
    emitter.emit("newListener", name, listener.listener ?? listener);
    events = emitter._events;
  }
  const existing = events[name];
  if (existing === undefined) {
    events[name] = listener;
    emitter._eventsCount += 1;
    return emitter;
  }
  const list = typeof existing === "function" ? [existing] : existing;
  if (prepend) list.unshift(listener);
  else list.push(listener);
  events[name] = list;
  const max = emitter._maxListeners ?? maxListeners;
  if (max > 0 && list.length > max && !warned.has(list)) {
    warned.add(list);
    const label = typeof name === "symbol" ? name.toString() : name;
    const warning = Object.assign(
      new Error(
        `Possible EventEmitter memory leak detected. ${list.length} ${label} listeners added to ` +
          `[${emitter.constructor?.name}]. MaxListeners is ${max}. Use emitter.setMaxListeners() to increase limit`,
      ),
      { name: "MaxListenersExceededWarning", emitter, type: name, count: list.length },
    );
    emitWarning(warning);
  }
  return emitter;
}

/** `listener` as a listener that runs once for `name` on `emitter`. */
function onceWrapper(emitter: Emitter, name: Name, listener: Listener): OnceWrapper {
  let fired = false;
  const wrapper = ((...args: unknown[]) => {
    if (fired) return undefined;
    fired = true;
    emitter.removeListener(name, wrapper);
    return Reflect.apply(listener, emitter, args);
  }) as OnceWrapper;
  wrapper.listener = listener;
  return wrapper;
}

/** The listeners of `name` on `emitter`, unwrapped from `once` with `unwrap`. */
function listenersOf(emitter: Emitter, name: Name, unwrap: boolean): Listener[] {
  const list = emitter._events?.[name];
  if (list === undefined) return [];
  if (typeof list === "function") return [unwrap ? (list.listener ?? list) : list];
  return unwrap ? list.map((entry) => entry.listener ?? entry) : list.slice();
}

function addListener(this: Emitter, name: Name, listener: unknown): Emitter {
  return add(this, name, listener, false);
}

function removeListener(this: Emitter, name: Name, listener: unknown): Emitter {
  checkListener(listener);
  const events = this._events;
  const list = events?.[name];
  if (list === undefined) return this;
  let removed: Listener | undefined;
  if (list === listener || (typeof list === "function" && list.listener === listener)) {
    removed = list as Listener;
    this._eventsCount -= 1;
    if (this._eventsCount === 0) this._events = Object.create(null);
    else delete events[name];
  } else if (typeof list !== "function") {
    let index = list.length - 1;
    while (index >= 0 && list[index] !== listener && list[index]?.listener !== listener) index -= 1;
    if (index < 0) return this;
    removed = list[index];
    list.splice(index, 1);
    if (list.length === 1) events[name] = list[0];
  }
  if (removed !== undefined && this._events.removeListener !== undefined) {
    this.emit("removeListener", name, removed.listener ?? removed);
  }
  return this;
}

Object.assign(EventEmitter.prototype, {
  _events: undefined,
  _eventsCount: 0,
  _maxListeners: undefined,

  setMaxListeners(this: Emitter, n: unknown): Emitter {
    validateNumber(n, "setMaxListeners", 0);
    this._maxListeners = n;
    return this;
  },

  getMaxListeners(this: Emitter): number {
    return this._maxListeners ?? maxListeners;
  },

  emit(this: Emitter, name: Name, ...args: unknown[]): boolean {
    const events = this._events;
    if (name === "error" && events?.[errorMonitor] !== undefined) this.emit(errorMonitor, ...args);
    const handler = events?.[name];
    if (handler === undefined) {
      if (name !== "error") return false;
      const error = args[0];
      if (error instanceof Error) throw error;
      const shown = inspect(error);
      throw Object.assign(coded(Error, "ERR_UNHANDLED_ERROR", `Unhandled error. (${shown})`), { context: error });
    }
    if (typeof handler === "function") {
      Reflect.apply(handler, this, args);
    } else {
      const listeners = handler.slice();
      for (let index = 0; index < listeners.length; index++) Reflect.apply(listeners[index] as Listener, this, args);
    }
    return true;
  },

  addListener,
  on: addListener,

  prependListener(this: Emitter, name: Name, listener: unknown): Emitter {
    return add(this, name, listener, true);
  },

  once(this: Emitter, name: Name, listener: unknown): Emitter {
    checkListener(listener);
    return this.on(name, onceWrapper(this, name, listener));
  },

  prependOnceListener(this: Emitter, name: Name, listener: unknown): Emitter {
    checkListener(listener);
    return this.prependListener(name, onceWrapper(this, name, listener));
  },

  removeListener,
  off: removeListener,

  removeAllListeners(this: Emitter, ...names: [Name?]): Emitter {
    const events = this._events;
    if (events === undefined) return this;
    if (events.removeListener === undefined) {
      if (names.length === 0) {
        this._events = Object.create(null);
        this._eventsCount = 0;
      } else if (events[names[0] as Name] !== undefined) {
        this._eventsCount -= 1;
        if (this._eventsCount === 0) this._events = Object.create(null);
        else delete events[names[0] as Name];
      }
      return this;
    }
    if (names.length === 0) {
      for (const name of Reflect.ownKeys(events)) {
        if (name !== "removeListener") this.removeAllListeners(name);
      }
      this.removeAllListeners("removeListener");
      this._events = Object.create(null);
      this._eventsCount = 0;
      return this;
    }
    const name = names[0] as Name;
    for (const listener of listenersOf(this, name, false).reverse()) this.removeListener(name, listener);
    return this;
  },

  listeners(this: Emitter, name: Name): Listener[] {
    return listenersOf(this, name, true);
  },

  rawListeners(this: Emitter, name: Name): Listener[] {
    return listenersOf(this, name, false);
  },

  listenerCount(this: Emitter, name: Name, listener?: Listener | null): number {
    const all = listenersOf(this, name, false);
    if (listener == null) return all.length;
    return all.filter((entry) => entry === listener || entry.listener === listener).length;
  },

  eventNames(this: Emitter): Name[] {
    if (this._eventsCount === 0) return [];
    return Reflect.ownKeys(this._events).filter((name) => this._events[name] !== undefined);
  },
});

/** Throw `ERR_INVALID_ARG_TYPE` when `signal` is no `AbortSignal`. */
function checkSignal(signal: unknown): asserts signal is AbortSignal | undefined {
  if (signal !== undefined && !(signal instanceof Signal)) {
    throw invalidArgType("options.signal", "an instance of AbortSignal", signal);
  }
}

/** Listen to `name` on an emitter or a target, and give the function that stops it. */
function listen(source: Emitter | EventTarget, name: Name, listener: Listener, once: boolean): () => void {
  if (isTarget(source)) {
    source.addEventListener(name as string, listener as EventListener, { once });
    return () => source.removeEventListener(name as string, listener as EventListener);
  }
  if (once) source.once(name, listener);
  else source.on(name, listener);
  return () => source.removeListener(name, listener);
}

export function once(
  emitter: EventEmitter | EventTarget,
  name: Name,
  options: { signal?: AbortSignal } = {},
): Promise<unknown[]> {
  let source: Emitter | EventTarget;
  try {
    source = checkEmitter(emitter);
    validateObject(options, "options");
    checkSignal(options.signal);
  } catch (error) {
    return Promise.reject(error);
  }
  const signal = options.signal;
  if (signal?.aborted) return Promise.reject(abortError(signal));
  return new Promise((resolve, reject) => {
    const stops: (() => void)[] = [];
    const finish = () => {
      for (const stop of stops) stop();
    };
    stops.push(
      listen(
        source,
        name,
        (...args) => {
          finish();
          resolve(args);
        },
        true,
      ),
    );
    if (name !== "error" && !isTarget(source)) {
      stops.push(
        listen(
          source,
          "error",
          (error) => {
            finish();
            reject(error);
          },
          true,
        ),
      );
    }
    if (signal !== undefined) {
      const abort = () => {
        finish();
        reject(abortError(signal));
      };
      signal.addEventListener("abort", abort, { once: true });
      stops.push(() => signal.removeEventListener("abort", abort));
    }
  });
}

/** A step of the iterator of `on`, which an event or an error settles. */
interface Waiter {
  resolve: (result: IteratorResult<unknown[]>) => void;
  reject: (error: unknown) => void;
}

function onEach(
  emitter: EventEmitter | EventTarget,
  name: Name,
  options: { signal?: AbortSignal; close?: readonly Name[] } = {},
): AsyncIterableIterator<unknown[]> & AsyncDisposable {
  const source = checkEmitter(emitter);
  validateObject(options, "options");
  const signal = options.signal;
  checkSignal(signal);
  if (signal?.aborted) throw abortError(signal);
  const events: unknown[][] = [];
  const waiters: Waiter[] = [];
  const stops: (() => void)[] = [];
  let failure: unknown;
  let finished = false;
  const stop = () => {
    for (const each of stops.splice(0)) each();
  };
  const fail = (error: unknown) => {
    finished = true;
    const waiter = waiters.shift();
    if (waiter === undefined) failure = error;
    else waiter.reject(error);
    stop();
  };
  const close = () => {
    finished = true;
    for (const waiter of waiters.splice(0)) waiter.resolve({ value: undefined, done: true });
    stop();
  };
  stops.push(
    listen(
      source,
      name,
      (...args) => {
        const waiter = waiters.shift();
        if (waiter === undefined) events.push(args);
        else waiter.resolve({ value: args, done: false });
      },
      false,
    ),
  );
  if (name !== "error" && !isTarget(source)) stops.push(listen(source, "error", fail, false));
  for (const closing of options.close ?? []) stops.push(listen(source, closing, close, false));
  if (signal !== undefined) {
    const abort = () => fail(abortError(signal));
    signal.addEventListener("abort", abort, { once: true });
    stops.push(() => signal.removeEventListener("abort", abort));
  }
  return {
    next(): Promise<IteratorResult<unknown[]>> {
      const value = events.shift();
      if (value !== undefined) return Promise.resolve({ value, done: false });
      if (failure !== undefined) {
        const error = failure;
        failure = undefined;
        return Promise.reject(error);
      }
      if (finished) return Promise.resolve({ value: undefined, done: true });
      return new Promise((resolve, reject) => waiters.push({ resolve, reject }));
    },
    return(): Promise<IteratorResult<unknown[]>> {
      close();
      return Promise.resolve({ value: undefined, done: true });
    },
    throw(error: unknown): Promise<IteratorResult<unknown[]>> {
      if (!(error instanceof Error)) throw invalidArgType("EventEmitter.AsyncIterator", "an instance of Error", error);
      fail(error);
      return undefined as unknown as Promise<IteratorResult<unknown[]>>;
    },
    [Symbol.asyncIterator]() {
      return this;
    },
    [Symbol.asyncDispose](): Promise<void> {
      close();
      return Promise.resolve();
    },
  };
}

export { onEach as on };

export function getEventListeners(emitter: EventEmitter | EventTarget, name: Name): unknown[] {
  const source = checkEmitter(emitter);
  if (isTarget(source)) return targetListeners(source, name as string);
  return listenersOf(source, name, true);
}

export function getMaxListeners(emitter: EventEmitter | EventTarget): number {
  const source = checkEmitter(emitter);
  if (isTarget(source)) return targetMaxima.get(source) ?? maxListeners;
  return source.getMaxListeners();
}

export function setMaxListeners(n = maxListeners, ...emitters: (EventEmitter | EventTarget)[]): void {
  validateNumber(n, "setMaxListeners", 0);
  if (emitters.length === 0) maxListeners = n;
  for (const emitter of emitters) {
    const source = checkEmitter(emitter);
    if (isTarget(source)) targetMaxima.set(source, n);
    else source.setMaxListeners(n);
  }
}

export function listenerCount(emitter: EventEmitter | EventTarget, name: Name): number {
  const source = checkEmitter(emitter);
  if (isTarget(source)) return targetListeners(source, name as string).length;
  return source.listenerCount(name);
}

export function addAbortListener(signal: AbortSignal, listener: (event?: Event) => void): Disposable {
  if (!(signal instanceof Signal)) throw invalidArgType("signal", "an instance of AbortSignal", signal);
  if (typeof listener !== "function") throw invalidArgType("listener", "of type function", listener);
  if (signal.aborted) {
    queueMicrotask(() => listener());
    return { [Symbol.dispose]() {} };
  }
  signal.addEventListener("abort", listener, { once: true });
  return {
    [Symbol.dispose]() {
      signal.removeEventListener("abort", listener);
    },
  };
}

Object.defineProperty(EventEmitter, "defaultMaxListeners", {
  enumerable: true,
  get: () => maxListeners,
  set: (n: unknown) => {
    validateNumber(n, "defaultMaxListeners", 0);
    maxListeners = n;
  },
});

Object.assign(EventEmitter, {
  EventEmitter,
  init,
  errorMonitor,
  once,
  on: onEach,
  getEventListeners,
  getMaxListeners,
  setMaxListeners,
  listenerCount,
  addAbortListener,
});

interface EventEmitterConstructor {
  new (options?: object): EventEmitter;
  (options?: object): void;
  readonly prototype: EventEmitter;
  defaultMaxListeners: number;
  EventEmitter: EventEmitterConstructor;
  init: typeof init;
  errorMonitor: typeof errorMonitor;
  once: typeof once;
  on: typeof onEach;
  getEventListeners: typeof getEventListeners;
  getMaxListeners: typeof getMaxListeners;
  setMaxListeners: typeof setMaxListeners;
  listenerCount: typeof listenerCount;
  addAbortListener: typeof addAbortListener;
}

const exported = EventEmitter as unknown as EventEmitterConstructor;

export { exported as EventEmitter };
export default exported;
