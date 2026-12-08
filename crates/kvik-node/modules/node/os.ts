/** The code of `node:os`: the facts of the machine, of the user, and the constants. */

import {
  osConstants,
  osLoadavg,
  osMemory,
  osParallelism,
  osUname,
  osUptime,
  osUserInfo,
} from "kvik:internal/node/native";
import { Buffer, type BufferEncoding } from "node:buffer";

export interface CpuInfo {
  model: string;
  speed: number;
  times: { user: number; nice: number; sys: number; idle: number; irq: number };
}

export interface UserInfo<T = string | Buffer> {
  uid: number;
  gid: number;
  username: T;
  homedir: T;
  shell: T;
}

/** The `process` global, which `node:os` reads as Node does: `os.homedir()` follows a change of `process.env.HOME`. */
const { process } = globalThis as unknown as {
  process: { arch: string; platform: string; env: Record<string, string> };
};

export const EOL = "\n";
export const devNull = "/dev/null";

export const arch = (): string => process.arch;
export const platform = (): string => process.platform;
export const type = (): string => osUname()[0];
export const release = (): string => osUname()[1];
export const version = (): string => osUname()[2];
export const machine = (): string => osUname()[3];
export const hostname = (): string => osUname()[4];
export const totalmem = (): number => osMemory()[0];
export const freemem = (): number => osMemory()[1];
export const uptime = (): number => osUptime();
export const loadavg = (): number[] => osLoadavg();
export const availableParallelism = (): number => osParallelism();
export const endianness = (): "BE" | "LE" => (new Uint8Array(new Uint16Array([1]).buffer)[0] === 1 ? "LE" : "BE");

export function homedir(): string {
  return process.env.HOME ?? osUserInfo().homedir;
}

export function tmpdir(): string {
  const env = process.env;
  const folder = env.TMPDIR || env.TMP || env.TEMP || "/tmp";
  return folder.length > 1 && folder.endsWith("/") ? folder.slice(0, -1) : folder;
}

/** One entry for each CPU: kvik knows their count, not their model, speed, or times. */
export function cpus(): CpuInfo[] {
  return Array.from({ length: osParallelism() }, () => ({
    model: "",
    speed: 0,
    times: { user: 0, nice: 0, sys: 0, idle: 0, irq: 0 },
  }));
}

/** The user of the process; with `encoding: "buffer"`, its texts are `Buffer`s. */
export function userInfo(options?: { encoding?: BufferEncoding | "buffer" }): UserInfo {
  const info: UserInfo = Object.assign(Object.create(null), osUserInfo());
  if (options?.encoding === "buffer") {
    for (const key of ["username", "homedir", "shell"] as const) {
      (info as unknown as Record<string, unknown>)[key] = Buffer.from(info[key] as string);
    }
  }
  return info;
}

/** A table of constants with no prototype, as Node gives it. */
const table = (entries: Record<string, number>): Record<string, number> => Object.assign(Object.create(null), entries);

const native = osConstants();

export const constants = Object.assign(Object.create(null), {
  UV_UDP_REUSEADDR: 4,
  dlopen: table(native.dlopen),
  errno: table(native.errno),
  signals: Object.freeze(table(native.signals)),
  priority: table({
    PRIORITY_LOW: 19,
    PRIORITY_BELOW_NORMAL: 10,
    PRIORITY_NORMAL: 0,
    PRIORITY_ABOVE_NORMAL: -7,
    PRIORITY_HIGH: -14,
    PRIORITY_HIGHEST: -20,
  }),
});

const os = {
  arch,
  availableParallelism,
  cpus,
  endianness,
  freemem,
  homedir,
  hostname,
  loadavg,
  platform,
  release,
  tmpdir,
  totalmem,
  type,
  userInfo,
  uptime,
  version,
  machine,
  constants,
  EOL,
  devNull,
};
const facts = [arch, availableParallelism, endianness, freemem, homedir, hostname, platform, release, tmpdir];
for (const fact of [...facts, totalmem, type, uptime, version, machine]) {
  Object.defineProperty(fact, Symbol.toPrimitive, { value: () => fact() });
}
Object.defineProperties(os, {
  constants: { writable: false, configurable: false },
  EOL: { writable: false },
  devNull: { writable: false },
});

export default os;
