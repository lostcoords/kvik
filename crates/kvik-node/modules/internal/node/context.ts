/**
 * The async context of `node:async_hooks`: the stores of each `AsyncLocalStorage` that the running code sees. The
 * engine keeps it: a timer, an immediate, a tick, a microtask, and the completion of a native operation run in the
 * context of their set. A promise job runs in no context: QuickJS-NG has no hook around a reaction job, so the engine
 * cannot tell the context of the code that awaits.
 */

import { asyncContext, setAsyncContext } from "kvik:internal/native";

/** The stores of one context, by storage. A frame never changes: a run makes a new one. */
export type Frame = ReadonlyMap<object, unknown>;

const EMPTY: Frame = new Map();

/** The context that the running code sees. */
export function currentFrame(): Frame {
  return (asyncContext() as Frame | undefined) ?? EMPTY;
}

/** Make `frame` the context of the running code until the callback around it ends, as `enterWith` does. */
export function enterFrame(frame: Frame): void {
  setAsyncContext(frame.size === 0 ? undefined : frame);
}

/**
 * Call `fn` with `args` in `frame`, and come back to the context before it, also when `fn` throws.
 *
 * @param frame The context of the call.
 * @param fn The function.
 * @param thisArg The `this` of the call.
 * @param args The arguments.
 * @returns What `fn` returns.
 */
export function runInFrame<A extends unknown[], R>(
  frame: Frame,
  fn: (this: unknown, ...args: A) => R,
  thisArg: unknown,
  args: A,
): R {
  const previous = asyncContext();
  enterFrame(frame);
  try {
    return Reflect.apply(fn, thisArg, args);
  } finally {
    setAsyncContext(previous);
  }
}
