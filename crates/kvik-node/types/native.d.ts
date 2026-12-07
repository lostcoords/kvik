/** The native module of the modules of Node. */

declare module "kvik:internal/node/native" {
  /** The absolute path of the current folder of the process. It throws an `Error` when the folder is gone. */
  export function cwd(): string;

  /** The name of the platform, as `process.platform` in Node: `darwin`, `linux`, `win32`, and so on. */
  export function platform(): string;

  /** Whether `value` is a JavaScript `Proxy`. */
  export function isProxy(value: unknown): boolean;
}
