/**
 * The code of `node:timers/promises`: `setTimeout` and `setImmediate` as promises, `setInterval` as an async iterator,
 * and `scheduler`, each with an `AbortSignal` and `ref`. Its declaration is `types/timers.d.ts`.
 */

import { abortError, invalidArgType } from "kvik:internal/node/errors";
import { setImmediate as immediate, setInterval as interval, setTimeout as timeout } from "kvik:internal/node/timers";
import { validateNumber, validateObject } from "kvik:internal/node/validators";
import { AbortSignal as Signal } from "kvik:internal/web/events";
import type * as Declared from "node:timers/promises";

/** Check the delay and the options of a timer as Node does, and give the options. */
function checked(delay: unknown, options: unknown): Declared.TimerOptions {
  if (delay !== undefined) validateNumber(delay, "delay");
  validateObject(options, "options");
  const { signal, ref } = options as Declared.TimerOptions;
  if (signal !== undefined && !(signal instanceof Signal)) {
    throw invalidArgType("options.signal", "an instance of AbortSignal", signal);
  }
  if (ref !== undefined && typeof ref !== "boolean") throw invalidArgType("options.ref", "of type boolean", ref);
  return options as Declared.TimerOptions;
}

/** A promise of `value` once the handle that `start` gives calls back, or of the `AbortError` of `options.signal`. */
function waiting<T>(
  delay: unknown,
  value: T,
  options: unknown,
  start: (done: () => void) => { unref: () => unknown; [Symbol.dispose]: () => void },
): Promise<T> {
  let signal: AbortSignal | undefined;
  let ref: boolean | undefined;
  try {
    ({ signal, ref } = checked(delay, options));
  } catch (error) {
    return Promise.reject(error);
  }
  if (signal?.aborted) return Promise.reject(abortError(signal));
  return new Promise<T>((resolve, reject) => {
    const onAbort = () => {
      handle[Symbol.dispose]();
      reject(abortError(signal));
    };
    const handle = start(() => {
      signal?.removeEventListener("abort", onAbort);
      resolve(value);
    });
    if (ref === false) handle.unref();
    signal?.addEventListener("abort", onAbort, { once: true });
  });
}

/** Resolve with `value` after `delay` milliseconds. */
export function setTimeout<T = void>(delay?: number, value?: T, options: Declared.TimerOptions = {}): Promise<T> {
  return waiting(delay, value as T, options, (done) => timeout(done, delay));
}

/** Resolve with `value` in the immediates phase of the next turn. */
export function setImmediate<T = void>(value?: T, options: Declared.TimerOptions = {}): Promise<T> {
  return waiting(undefined, value as T, options, (done) => immediate(done));
}

/** Yield `value` every `delay` milliseconds, until the loop ends or `options.signal` aborts. */
export async function* setInterval<T = void>(
  delay?: number,
  value?: T,
  options: Declared.TimerOptions = {},
): AsyncGenerator<T> {
  const { signal, ref } = checked(delay, options);
  if (signal?.aborted) throw abortError(signal);
  let ticks = 0;
  let wake: (() => void) | undefined;
  let fail: ((error: Error) => void) | undefined;
  const ticker = interval(() => {
    ticks += 1;
    wake?.();
  }, delay);
  if (ref === false) ticker.unref();
  const onAbort = () => {
    ticker.close();
    fail?.(abortError(signal));
  };
  signal?.addEventListener("abort", onAbort, { once: true });
  try {
    while (!signal?.aborted) {
      if (ticks === 0) {
        await new Promise<void>((resolve, reject) => {
          wake = resolve;
          fail = reject;
        });
      }
      for (; ticks > 0; ticks -= 1) yield value as T;
    }
    throw abortError(signal);
  } finally {
    ticker.close();
    signal?.removeEventListener("abort", onAbort);
  }
}

/** The scheduler of the proposal for web schedulers: `wait` and `yield`. */
class Scheduler {
  wait(delay: number, options?: Declared.TimerOptions): Promise<void> {
    return setTimeout(delay, undefined, options);
  }

  yield(): Promise<void> {
    return setImmediate();
  }
}

export const scheduler: Declared.Scheduler = new Scheduler();

const promises: typeof Declared.default = { setTimeout, setImmediate, setInterval, scheduler };
export default promises;
