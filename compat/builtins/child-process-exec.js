// node:child_process: exec and execFile, their errors, timeouts, maxBuffer, and their promise forms.
import { exec, execFile } from "node:child_process";
import { promisify } from "node:util";

const log = (...a) => console.log(...a);
await new Promise((r) =>
  exec("echo out; echo err >&2", (e, so, se) => {
    log(e, JSON.stringify(so), JSON.stringify(se));
    r();
  }),
);
await new Promise((r) =>
  exec("exit 4", (e, so, se) => {
    log(e.message, e.code, e.killed, e.signal, e.cmd, JSON.stringify(so));
    r();
  }),
);
await new Promise((r) =>
  execFile("nope-xyz", ["q"], (e) => {
    log(e.message, e.code, e.errno, e.syscall, e.path, JSON.stringify(e.spawnargs), e.cmd);
    r();
  }),
);
await new Promise((r) =>
  execFile("sh", ["-c", "printf abc"], { encoding: "buffer" }, (e, so) => {
    log(e, Buffer.isBuffer(so), so.toString());
    r();
  }),
);
await new Promise((r) =>
  execFile("sleep", ["5"], { timeout: 50 }, (e) => {
    log(e.message.split("\n")[0], e.code, e.killed, e.signal);
    r();
  }),
);
await new Promise((r) =>
  exec("yes | head -c 2000", { maxBuffer: 100 }, (e, so) => {
    log(e.code, e.message, so.length);
    r();
  }),
);
log(JSON.stringify(await promisify(exec)("echo p")));
try {
  await promisify(execFile)("sh", ["-c", "echo x; exit 2"]);
} catch (e) {
  log(e.code, JSON.stringify(e.stdout), JSON.stringify(e.stderr));
}
