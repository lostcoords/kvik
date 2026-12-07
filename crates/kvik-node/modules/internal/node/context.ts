/**
 * The async context of `node:async_hooks`: the stores of each `AsyncLocalStorage` that the running code sees. A timer,
 * an immediate, a tick, and a microtask run in the context of their set. A promise reaction and an `await` keep the
 * context of their run: QuickJS-NG has no hook around a reaction job.
 */

/** The stores of one context, by storage. A frame never changes: a run makes a new one. */
export type Frame = ReadonlyMap<object, unknown>;

const EMPTY: Frame = new Map();

let current: Frame = EMPTY;

/** The context that the running code sees. */
export function currentFrame(): Frame {
  return current;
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
  const previous = current;
  current = frame;
  try {
    return Reflect.apply(fn, thisArg, args);
  } finally {
    current = previous;
  }
}

/** Make `frame` the context of the running code until the run around it ends, as `enterWith` does. */
export function enterFrame(frame: Frame): void {
  current = frame;
}

/**
 * `callback`, which runs in the context of now. Outside every context it stays as it is, so a timer pays nothing.
 *
 * @param callback The function of a timer, an immediate, a tick, or a microtask.
 * @returns The function to schedule.
 */
export function bound<A extends unknown[]>(callback: (...args: A) => void): (...args: A) => void {
  const frame = current;
  if (frame === EMPTY || typeof callback !== "function") return callback;
  return function (this: unknown, ...args: A) {
    runInFrame(frame, callback, this, args);
  };
}
