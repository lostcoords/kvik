/** The timers of Node: the timer globals, and `node:timers/promises`. */
declare module "node:timers" {
  import type * as Promises from "node:timers/promises";

  export const setTimeout: typeof globalThis.setTimeout;
  export const clearTimeout: typeof globalThis.clearTimeout;
  export const setImmediate: typeof globalThis.setImmediate;
  export const clearImmediate: typeof globalThis.clearImmediate;
  export const setInterval: typeof globalThis.setInterval;
  export const clearInterval: typeof globalThis.clearInterval;
  export const promises: typeof Promises.default;

  const timers: {
    readonly setTimeout: typeof setTimeout;
    readonly clearTimeout: typeof clearTimeout;
    readonly setImmediate: typeof setImmediate;
    readonly clearImmediate: typeof clearImmediate;
    readonly setInterval: typeof setInterval;
    readonly clearInterval: typeof clearInterval;
    readonly promises: typeof promises;
  };
  export default timers;
}

declare module "node:timers/promises" {
  /** The options of a timer: a signal that cancels it, and whether it keeps the loop alive (default `true`). */
  export interface TimerOptions {
    ref?: boolean;
    signal?: AbortSignal;
  }

  /** The scheduler of the proposal for web schedulers. */
  export interface Scheduler {
    /** Resolve after `delay` milliseconds. */
    wait: (delay: number, options?: TimerOptions) => Promise<void>;
    /** Resolve in the immediates phase of the next turn. */
    yield: () => Promise<void>;
  }

  export function setTimeout<T = void>(delay?: number, value?: T, options?: TimerOptions): Promise<T>;
  export function setImmediate<T = void>(value?: T, options?: TimerOptions): Promise<T>;
  export function setInterval<T = void>(delay?: number, value?: T, options?: TimerOptions): AsyncGenerator<T>;
  export const scheduler: Scheduler;

  const promises: {
    readonly setTimeout: typeof setTimeout;
    readonly setImmediate: typeof setImmediate;
    readonly setInterval: typeof setInterval;
    readonly scheduler: typeof scheduler;
  };
  export default promises;
}
