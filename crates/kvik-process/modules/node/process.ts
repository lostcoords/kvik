/**
 * The code of `node:process`: re-exports the global `process` object and its named properties. Its declaration is
 * `types/node-process.d.ts`.
 */

import process from "kvik:internal/process/core";

export const {
  argv,
  argv0,
  arch,
  chdir,
  cwd,
  emitWarning,
  env,
  execArgv,
  execPath,
  exit,
  getegid,
  geteuid,
  getgid,
  getuid,
  hrtime,
  kill,
  memoryUsage,
  nextTick,
  pid,
  platform,
  ppid,
  release,
  stderr,
  stdin,
  stdout,
  title,
  umask,
  uptime,
  version,
  versions,
} = process;

export default process;
