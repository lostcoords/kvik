declare module "kvik:internal/native" {
  /** Send an entry of `console` to the console function of the host. */
  export function writeConsole(level: "debug" | "info" | "warn" | "error", text: string): void;

  /** Call `callback` with `args` before the next promise jobs, as `process.nextTick`. */
  export function nextTick<A extends unknown[]>(callback: (...args: A) => void, ...args: A): void;
}
