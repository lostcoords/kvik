/** Operating-system utilities and constants, matching `node:os`. */
declare module "node:os" {
  export interface CpuInfo {
    model: string;
    speed: number;
    times: {
      user: number;
      nice: number;
      sys: number;
      idle: number;
      irq: number;
    };
  }

  export interface UserInfo {
    uid: number;
    gid: number;
    username: string;
    homedir: string;
    shell: string;
  }

  export const EOL: "\n";
  export const devNull: "/dev/null";
  export function arch(): string;
  export function availableParallelism(): number;
  export function cpus(): CpuInfo[];
  export function endianness(): "BE" | "LE";
  export function freemem(): number;
  export function homedir(): string;
  export function hostname(): string;
  export function loadavg(): number[];
  export function machine(): string;
  export function platform(): string;
  export function release(): string;
  export function tmpdir(): string;
  export function totalmem(): number;
  export function type(): string;
  export function uptime(): number;
  /** The user of the process; with `encoding: "buffer"`, its texts are `Buffer`s. */
  export function userInfo(options?: { encoding?: import("node:buffer").BufferEncoding | "buffer" }): UserInfo;
  export function version(): string;

  export const constants: {
    readonly signals: Readonly<Record<string, number>>;
    readonly errno: Readonly<Record<string, number>>;
    readonly priority: Readonly<Record<string, number>>;
    readonly dlopen: Readonly<Record<string, number>>;
    readonly UV_UDP_REUSEADDR: number;
  };

  const os: {
    readonly EOL: typeof EOL;
    readonly devNull: typeof devNull;
    readonly arch: typeof arch;
    readonly availableParallelism: typeof availableParallelism;
    readonly constants: typeof constants;
    readonly cpus: typeof cpus;
    readonly endianness: typeof endianness;
    readonly freemem: typeof freemem;
    readonly homedir: typeof homedir;
    readonly hostname: typeof hostname;
    readonly loadavg: typeof loadavg;
    readonly machine: typeof machine;
    readonly platform: typeof platform;
    readonly release: typeof release;
    readonly tmpdir: typeof tmpdir;
    readonly totalmem: typeof totalmem;
    readonly type: typeof type;
    readonly uptime: typeof uptime;
    readonly userInfo: typeof userInfo;
    readonly version: typeof version;
  };
  export default os;
}
