/**
 * The code of `node:events`: `EventEmitter`, `once`, `on`, `errorMonitor`, `getEventListeners`, `getMaxListeners`,
 * and `setMaxListeners`. Its declaration is `types/events.d.ts`. `EventEmitter` is a function, as in Node, so a class
 * of a CommonJS package can call it with `EventEmitter.call(this)`. The listeners live in `_events`, which some
 * packages read.
 */

import { coded, invalidArgType, show } from "kvik:internal/node/errors";
import { validateNumber } from "kvik:internal/node/validators";
import { emitWarning } from "kvik:internal/node/warnings";
import { AbortSignal as Signal, EventTarget as Target } from "kvik:internal/web/events";
import type * as Declared from "node:events";
import type { EventEmitter as Emitting } from "node:events";

type Name = string | symbol;
type Listener = ((...args: unknown[]) => unknown) & { listener?: Listener };

/** A listener of `once`, which removes itself before it calls `listener`. */
interface OnceWrapper extends Listener {
  listener: Listener;
}

/** The fields of an emitter, which Node keeps on the object. */
interface Emitter {
  _events: Record<Name, Listener | Listener[] | undefined> & { [warned]?: Set<Name> };
  _eventsCount: number;
  _maxListeners: number | undefined;
  emit: (name: Name, ...args: unknown[]) => boolean;
  removeAllListeners: (name?: Name) => Emitter;
}

/** The names that warned of too many listeners already. */
const warned = Symbol("warned");

export const errorMonitor: typeof Declared.errorMonitor = Symbol("events.errorMonitor") as never;

let defaultMaxListeners = 10;

/** Throw `ERR_INVALID_ARG_TYPE` when `listener` is no function. */
function checkListener(listener: unknown): asserts listener is Listener {
  if (typeof listener !== "function") throw invalidArgType("listener", "of type function", listener);
}

/** The fields of a new emitter, or of an emitter whose `_events` is the one of its prototype. */
function init(this: Emitter): void {
  if (this._events === undefined || this._events === Object.getPrototypeOf(this)._events) {
    this._events = Object.create(null);
    this._eventsCount = 0;
  }
  this._maxListeners ??= undefined;
}

/** The function `EventEmitter` of Node: a constructor that a class of a CommonJS package also calls with `call`. */
function EventEmitter(this: Emitter, _options?: object): void {
  init.call(this);
}

EventEmitter.init = init;

/** Add `listener` for `name`, first with `prepend`, and warn once when the listeners pass the maximum. */
function addListener(emitter: Emitter, name: Name, listener: unknown, prepend: boolean): Emitter {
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
  const max = emitter._maxListeners ?? defaultMaxListeners;
  if (max > 0 && list.length > max && !events[warned]?.has(name)) {
    events[warned] ??= new Set();
    events[warned].add(name);
    const label = typeof name === "symbol" ? name.toString() : name;
    const warning = Object.assign(
      new Error(
        `Possible EventEmitter memory leak detected. ${list.length} ${label} listeners added to ` +
          `[${(emitter as object).constructor.name}]. MaxListeners is ${max}. Use emitter.setMaxListeners() to increase limit`,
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
  const wrapper = function (this: unknown, ...args: unknown[]) {
    if (fired) return undefined;
    fired = true;
    removeListener.call(emitter, name, wrapper);
    return Reflect.apply(listener, this, args);
  } as OnceWrapper;
  wrapper.listener = listener;
  return wrapper;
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
    const index = list.findLastIndex((entry) => entry === listener || entry.listener === listener);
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

/** The listeners of `name` on `emitter`, unwrapped from `once` with `unwrap`. */
function listenersOf(emitter: Emitter, name: Name, unwrap: boolean): Listener[] {
  const list = emitter._events?.[name];
  if (list === undefined) return [];
  const all = typeof list === "function" ? [list] : list;
  return unwrap ? all.map((entry) => entry.listener ?? entry) : [...all];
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
    return this._maxListeners ?? defaultMaxListeners;
  },

  emit(this: Emitter, name: Name, ...args: unknown[]): boolean {
    const events = this._events;
    if (name === "error" && events?.[errorMonitor] !== undefined) this.emit(errorMonitor, ...args);
    const handler = events?.[name];
    if (handler === undefined) {
      if (name !== "error") return false;
      const error = args[0];
      if (error instanceof Error) throw error;
      throw Object.assign(coded(Error, "ERR_UNHANDLED_ERROR", `Unhandled error. (${show(error)})`), {
        context: error,
      });
    }
    if (typeof handler === "function") {
      Reflect.apply(handler, this, args);
    } else {
      const listeners = handler.slice();
      for (let index = 0; index < listeners.length; index++) Reflect.apply(listeners[index] as Listener, this, args);
    }
    return true;
  },

  addListener(this: Emitter, name: Name, listener: unknown): Emitter {
    return addListener(this, name, listener, false);
  },

  on(this: Emitter, name: Name, listener: unknown): Emitter {
    return addListener(this, name, listener, false);
  },

  prependListener(this: Emitter, name: Name, listener: unknown): Emitter {
    return addListener(this, name, listener, true);
  },

  once(this: Emitter, name: Name, listener: unknown): Emitter {
    checkListener(listener);
    return addListener(this, name, onceWrapper(this, name, listener), false);
  },

  prependOnceListener(this: Emitter, name: Name, listener: unknown): Emitter {
    checkListener(listener);
    return addListener(this, name, onceWrapper(this, name, listener), true);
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
    for (const listener of listenersOf(this, name, false).reverse()) removeListener.call(this, name, listener);
    return this;
  },

  listeners(this: Emitter, name: Name): Listener[] {
    return listenersOf(this, name, true);
  },

  rawListeners(this: Emitter, name: Name): Listener[] {
    return listenersOf(this, name, false);
  },

  listenerCount(this: Emitter, name: Name, listener?: Listener): number {
    const all = listenersOf(this, name, false);
    if (listener === undefined) return all.length;
    return all.filter((entry) => entry === listener || entry.listener === listener).length;
  },

  eventNames(this: Emitter): Name[] {
    return this._eventsCount > 0 ? Reflect.ownKeys(this._events) : [];
  },
});

/** The `AbortError` of Node for an aborted `signal`. */
function abortError(signal: AbortSignal): Error {
  return Object.assign(coded(Error, "ABORT_ERR", "The operation was aborted"), {
    name: "AbortError",
    cause: signal.reason,
  });
}

/** Throw `ERR_INVALID_ARG_TYPE` when `signal` is no `AbortSignal`. */
function checkSignal(signal: unknown): asserts signal is AbortSignal | undefined {
  if (signal !== undefined && !(signal instanceof Signal)) {
    throw invalidArgType("options.signal", "an instance of AbortSignal", signal);
  }
}

/** Whether `value` is an `EventTarget` and no emitter. */
function isTarget(value: unknown): value is EventTarget {
  return value instanceof Target;
}

export function once(
  emitter: Emitting | EventTarget,
  name: Name,
  options: { signal?: AbortSignal } = {},
): Promise<unknown[]> {
  const signal = options.signal;
  checkSignal(signal);
  if (signal?.aborted) return Promise.reject(abortError(signal));
  return new Promise((resolve, reject) => {
    let cleanup = () => {};
    const abort = () => {
      cleanup();
      reject(abortError(signal as AbortSignal));
    };
    if (isTarget(emitter)) {
      const listener = (event: Event) => {
        signal?.removeEventListener("abort", abort);
        resolve([event]);
      };
      cleanup = () => emitter.removeEventListener(name as string, listener);
      emitter.addEventListener(name as string, listener, { once: true });
      signal?.addEventListener("abort", abort, { once: true });
      return;
    }
    const source = emitter as unknown as Emitting;
    const done = (...args: unknown[]) => {
      cleanup();
      resolve(args);
    };
    const failed = (error: unknown) => {
      cleanup();
      reject(error);
    };
    cleanup = () => {
      source.removeListener(name, done);
      if (name !== "error") source.removeListener("error", failed);
      signal?.removeEventListener("abort", abort);
    };
    source.once(name, done);
    if (name !== "error") source.once("error", failed);
    signal?.addEventListener("abort", abort, { once: true });
  });
}

export function on(
  emitter: Emitting | EventTarget,
  name: Name,
  options: { signal?: AbortSignal; close?: readonly Name[] } = {},
): AsyncIterableIterator<unknown[]> {
  const signal = options.signal;
  checkSignal(signal);
  if (signal?.aborted) throw abortError(signal);
  const events: unknown[][] = [];
  const waiting: { resolve: (result: IteratorResult<unknown[]>) => void; reject: (error: unknown) => void }[] = [];
  let failure: unknown;
  let finished = false;
  const push = (args: unknown[]) => {
    const next = waiting.shift();
    if (next === undefined) events.push(args);
    else next.resolve({ value: args, done: false });
  };
  const fail = (error: unknown) => {
    finished = true;
    const next = waiting.shift();
    if (next === undefined) failure = error;
    else next.reject(error);
    remove();
  };
  const close = () => {
    finished = true;
    for (const next of waiting.splice(0)) next.resolve({ value: undefined, done: true });
    remove();
  };
  const abort = () => fail(abortError(signal as AbortSignal));
  const listener = (...args: unknown[]) => push(args);
  const remove = () => {
    if (isTarget(emitter)) {
      emitter.removeEventListener(name as string, listener);
    } else {
      const source = emitter as unknown as Emitting;
      source.removeListener(name, listener);
      if (name !== "error") source.removeListener("error", fail);
      for (const closing of options.close ?? []) source.removeListener(closing, close);
    }
    signal?.removeEventListener("abort", abort);
  };
  if (isTarget(emitter)) {
    emitter.addEventListener(name as string, listener);
  } else {
    const source = emitter as unknown as Emitting;
    source.on(name, listener);
    if (name !== "error") source.on("error", fail);
    for (const closing of options.close ?? []) source.on(closing, close);
  }
  signal?.addEventListener("abort", abort, { once: true });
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
      return new Promise((resolve, reject) => waiting.push({ resolve, reject }));
    },
    return(): Promise<IteratorResult<unknown[]>> {
      close();
      return Promise.resolve({ value: undefined, done: true });
    },
    throw(error: unknown): Promise<IteratorResult<unknown[]>> {
      fail(error);
      return Promise.reject(error);
    },
    [Symbol.asyncIterator]() {
      return this;
    },
  };
}

export function getEventListeners(emitter: Emitting, name: Name): Listener[] {
  return listenersOf(emitter as unknown as Emitter, name, true);
}

export function getMaxListeners(emitter: Emitting): number {
  return (emitter as unknown as Emitting).getMaxListeners();
}

export function setMaxListeners(n = defaultMaxListeners, ...emitters: Emitting[]): void {
  validateNumber(n, "setMaxListeners", 0);
  if (emitters.length === 0) defaultMaxListeners = n;
  for (const emitter of emitters) emitter.setMaxListeners(n);
}

Object.defineProperty(EventEmitter, "defaultMaxListeners", {
  enumerable: true,
  get: () => defaultMaxListeners,
  set: (n: unknown) => {
    validateNumber(n, "defaultMaxListeners", 0);
    defaultMaxListeners = n;
  },
});

Object.assign(EventEmitter, {
  EventEmitter,
  errorMonitor,
  once,
  on,
  getEventListeners,
  getMaxListeners,
  setMaxListeners,
});

const exported = EventEmitter as unknown as typeof Declared.EventEmitter;

export { exported as EventEmitter };
export default exported;
