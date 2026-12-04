// The general native module of kvik: Rust functions for the built-in modules (crates/kvik/src/native). A tuple argument
// crosses as JSON, so an `undefined` item reaches Rust as `null`, and an optional item can take `undefined`.

// The general natives, which the core keeps: the console sink, the test wait, and the shape of an operation.
declare module "kvik:internal/native" {
  /** Wait until the runtime of the thread has nothing to run, for a test. */
  export function testWaitForSettled(): Promise<undefined>;

  /** Send an entry of `console` to the console function of the host. */
  export function writeConsole(level: "debug" | "info" | "warn" | "error", text: string): void;

  /** One operation in flight: its promise, and the function that asks it to stop. */
  export interface Operation<T> {
    readonly promise: Promise<T>;
    readonly cancel: () => void;
  }
}
