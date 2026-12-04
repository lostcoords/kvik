declare module "kvik:internal/native" {
  /** Send an entry of `console` to the console function of the host. */
  export function writeConsole(level: "debug" | "info" | "warn" | "error", text: string): void;

  /** One operation in flight: its promise, and the function that asks it to stop. */
  export interface Operation<T> {
    readonly promise: Promise<T>;
    readonly cancel: () => void;
  }
}
