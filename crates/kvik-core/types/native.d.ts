declare module "kvik:internal/native" {
  /** Send an entry of `console` to the console function of the host. */
  export function writeConsole(level: "debug" | "info" | "warn" | "error", text: string): void;

  /** Call `callback` with `args` before the next promise jobs, as `process.nextTick`. */
  export function nextTick<A extends unknown[]>(callback: (...args: A) => void, ...args: A): void;

  /** The async context of the running code, which each timer, immediate, tick, and completion takes at its set. */
  export function asyncContext(): unknown;

  /** Make `context` the async context of the running code, until the callback around it ends. */
  export function setAsyncContext(context: unknown): void;

  /** Make the timer `id` of `setTimeout` or `setInterval` keep the loop alive or not, as `ref` and `unref` do. */
  export function referenceTimer(id: number, referenced: boolean): void;

  /** Make the immediate `id` of `setImmediate` keep the loop alive or not, as `ref` and `unref` do. */
  export function referenceImmediate(id: number, referenced: boolean): void;

  /** Synchronously load and evaluate a synchronous module, returning its namespace object. */
  export function importSync<T = Record<string, unknown>>(name: string): T;
}
