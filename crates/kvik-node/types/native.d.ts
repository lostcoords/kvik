/** The native module of the modules of Node. */

declare module "kvik:internal/node/native" {
  /** The absolute path of the current folder of the process. It throws an `Error` when the folder is gone. */
  export function cwd(): string;

  /** The name of the platform, as `process.platform` in Node: `darwin`, `linux`, `win32`, and so on. */
  export function platform(): string;

  /** Whether `value` is a JavaScript `Proxy`. */
  export function isProxy(value: unknown): boolean;

  /** The byte count of `text` in UTF-8, with 3 bytes for a lone surrogate, as `Buffer.byteLength`. */
  export function utf8Length(text: string): number;

  /** The `uname` of the machine: the system name, its release, its version, the machine, and the host name. */
  export function osUname(): [string, string, string, string, string];

  /** The total and the free memory in bytes. */
  export function osMemory(): [number, number];

  /** The whole seconds since the boot. */
  export function osUptime(): number;

  /** The 1, 5, and 15 minute load averages. */
  export function osLoadavg(): number[];

  /** How many threads can run at once. */
  export function osParallelism(): number;

  /** The tables of `os.constants` that libc defines. */
  export function osConstants(): {
    readonly errno: Record<string, number>;
    readonly signals: Record<string, number>;
    readonly dlopen: Record<string, number>;
  };

  /** The user of the process, from the password database; throws when it has no entry. */
  export function osUserInfo(): { uid: number; gid: number; username: string; homedir: string; shell: string };
}
