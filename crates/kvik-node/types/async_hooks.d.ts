/**
 * `AsyncLocalStorage` and `AsyncResource` of Node. A store follows its run, and the callbacks of `setTimeout`,
 * `setInterval`, `setImmediate`, `queueMicrotask`, and the callback form of `node:fs` set in it. Unlike Node, a promise
 * reaction and the code after an `await` see no store: bind such code with `AsyncResource.bind` or
 * `AsyncLocalStorage.snapshot`.
 */
declare module "node:async_hooks" {
  /** A store that follows the calls in a run. */
  export class AsyncLocalStorage<T> {
    constructor(options?: { name?: string; defaultValue?: T });
    /** The name of the options, or `""`. */
    readonly name: string;
    /** The store of the running context, or the default value outside a run and after `disable`. */
    getStore(): T | undefined;
    /** Call `callback` with `args` with `store` as the store, and give what it returns. */
    run<R, A extends unknown[]>(store: T, callback: (...args: A) => R, ...args: A): R;
    /** Call `callback` with `args` with `undefined` as the store. */
    exit<R, A extends unknown[]>(callback: (...args: A) => R, ...args: A): R;
    /** Make `store` the store of the rest of the running code, until the run around it ends. */
    enterWith(store: T): void;
    /** Give the default value until the next `run` or `enterWith`. */
    disable(): void;
    /** `fn`, which runs with the stores of now. */
    static bind<F extends (...args: never[]) => unknown>(fn: F): F;
    /** A function that calls its first argument with the stores of now. */
    static snapshot(): <R, A extends unknown[]>(fn: (...args: A) => R, ...args: A) => R;
  }

  /** The stores of the moment of its creation, for the callbacks that it runs. */
  export class AsyncResource {
    /** `type` names the resource, and must be a string. */
    constructor(type: string, options?: object);
    /** Call `fn` with `thisArg` and `args` with the stores of the creation. */
    runInAsyncScope<R, A extends unknown[]>(fn: (this: unknown, ...args: A) => R, thisArg?: unknown, ...args: A): R;
    /** `fn`, which runs with the stores of the creation. */
    bind<F extends (...args: never[]) => unknown>(fn: F, thisArg?: unknown): F;
    /** A number of the resource. */
    asyncId(): number;
    /** 0: kvik tracks no trigger. */
    triggerAsyncId(): number;
    /** Nothing to do: it gives the resource. */
    emitDestroy(): this;
    /** `fn`, which runs with the stores of now. */
    static bind<F extends (...args: never[]) => unknown>(fn: F, type?: string, thisArg?: unknown): F;
  }

  const hooks: { AsyncLocalStorage: typeof AsyncLocalStorage; AsyncResource: typeof AsyncResource };
  export default hooks;
}
