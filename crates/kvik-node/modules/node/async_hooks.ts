/**
 * The code of `node:async_hooks`: `AsyncLocalStorage` and `AsyncResource`, on the async context that the engine keeps.
 * Its declaration is `types/async_hooks.d.ts`.
 */

import { currentFrame, enterFrame, type Frame, runInFrame } from "kvik:internal/node/context";
import { invalidArgType } from "kvik:internal/node/errors";

/**
 * `fn`, which runs in `frame` with `thisArg`, or with its own `this` without one. It keeps the `length` of `fn`.
 *
 * @param frame The context of each call.
 * @param fn The function.
 * @param thisArg The `this` of each call.
 * @returns The bound function.
 */
function boundIn<F extends (...args: never[]) => unknown>(frame: Frame, fn: F, thisArg?: unknown): F {
  if (typeof fn !== "function") throw invalidArgType("fn", "of type function", fn);
  const bound = function (this: unknown, ...args: never[]) {
    return runInFrame(frame, fn, thisArg === undefined ? this : thisArg, args);
  };
  return Object.defineProperty(bound, "length", { value: fn.length }) as unknown as F;
}

/** The frame of `frame` with `store` for `storage`. */
function withStore(frame: Frame, storage: object, store: unknown): Frame {
  return new Map(frame).set(storage, store);
}

export class AsyncLocalStorage<T> {
  readonly name: string;
  readonly #defaultValue: T | undefined;
  #disabled = false;

  constructor(options: { name?: string; defaultValue?: T } | undefined = undefined) {
    this.name = options?.name ?? "";
    this.#defaultValue = options?.defaultValue;
  }

  /** The store of the running context, or the default value outside a run and after `disable`. */
  getStore(): T | undefined {
    const frame = currentFrame();
    if (this.#disabled || !frame.has(this)) return this.#defaultValue;
    return frame.get(this) as T;
  }

  run<R, A extends unknown[]>(store: T, callback: (...args: A) => R, ...args: A): R {
    this.#disabled = false;
    return runInFrame(withStore(currentFrame(), this, store), callback, undefined, args);
  }

  /** Call `callback` with `args` with `undefined` as the store, as Node does. */
  exit<R, A extends unknown[]>(callback: (...args: A) => R, ...args: A): R {
    return this.run(undefined as T, callback, ...args);
  }

  enterWith(store: T): void {
    this.#disabled = false;
    enterFrame(withStore(currentFrame(), this, store));
  }

  disable(): void {
    this.#disabled = true;
  }

  /** `fn`, which runs in the context of now. */
  static bind<F extends (...args: never[]) => unknown>(fn: F): F {
    return boundIn(currentFrame(), fn);
  }

  /** A function that calls its first argument in the context of now. */
  static snapshot(): <R, A extends unknown[]>(fn: (...args: A) => R, ...args: A) => R {
    const frame = currentFrame();
    return (fn, ...args) => runInFrame(frame, fn, undefined, args);
  }
}

let lastAsyncId = 1;

export class AsyncResource {
  readonly #frame: Frame = currentFrame();
  readonly #asyncId = ++lastAsyncId;

  constructor(type: string, _options: object | undefined = undefined) {
    if (typeof type !== "string") throw invalidArgType("type", "of type string", type);
  }

  runInAsyncScope<R, A extends unknown[]>(fn: (this: unknown, ...args: A) => R, thisArg?: unknown, ...args: A): R {
    return runInFrame(this.#frame, fn, thisArg, args);
  }

  bind<F extends (...args: never[]) => unknown>(fn: F, thisArg?: unknown): F {
    return boundIn(this.#frame, fn, thisArg);
  }

  asyncId(): number {
    return this.#asyncId;
  }

  triggerAsyncId(): number {
    return 0;
  }

  emitDestroy(): this {
    return this;
  }

  static bind<F extends (...args: never[]) => unknown>(fn: F, type?: string, thisArg?: unknown): F {
    return new AsyncResource(type ?? "bound-anonymous-fn").bind(fn, thisArg);
  }
}

export default { AsyncLocalStorage, AsyncResource };
