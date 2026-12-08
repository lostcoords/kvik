// node:child_process: the sync forms, their results and errors, and the checks of the arguments.
import { execFileSync, execSync, spawn, spawnSync } from "node:child_process";

const log = (...a) => console.log(...a);
log(execFileSync("echo", ["a b"]).toString(), execSync("echo $((1+2))", { encoding: "utf8" }));
try {
  execFileSync("sh", ["-c", "echo so; echo se >&2; exit 5"], { stdio: "pipe" });
} catch (e) {
  log(e.message, e.status, e.signal, String(e.stdout), String(e.stderr), JSON.stringify(Object.keys(e)));
}
try {
  execSync("nope-xyz-cmd2", { stdio: "pipe" });
} catch (e) {
  log(e.message.split("\n")[0], e.status);
}
const s = spawnSync("nope-xyz");
log(
  s.error.message,
  s.error.code,
  s.error.errno,
  s.error.syscall,
  s.error.path,
  JSON.stringify(s.error.spawnargs),
  s.status,
  s.signal,
  s.output,
  s.pid,
  s.stdout,
  s.stderr,
  JSON.stringify(Object.keys(s)),
);
const t = spawnSync("sleep", ["5"], { timeout: 50 });
log(t.error.message, t.error.code, t.error.errno, t.status, t.signal);
const m = spawnSync("sh", ["-c", "head -c 5000 /dev/zero; sleep 2"], { maxBuffer: 10 });
log(m.error?.code, m.stdout.length, m.signal);
const i = spawnSync("cat", { input: "in-put", encoding: "utf8" });
log(JSON.stringify(i.stdout), JSON.stringify(Object.keys(i)));
const k = spawnSync("sh", ["-c", "kill -9 $$"]);
log(k.status, k.signal);
const inh = spawnSync("echo", ["inherited"], { stdio: "inherit" });
log(inh.stdout, JSON.stringify(inh.output));
try {
  spawn("");
} catch (e) {
  log(e.code, e.message);
}
try {
  spawn("x", 5);
} catch (e) {
  log(e.code, e.message);
}
try {
  spawn("x", { stdio: "bogus" });
} catch (e) {
  log(e.code, e.message);
}
try {
  spawn("sleep", ["1"]).kill("SIGNOPE");
} catch (e) {
  log(e.code, e.message);
}
{
  const r = spawnSync("echo $FOO $0 && pwd", {
    shell: true,
    cwd: "/tmp",
    env: { FOO: "bar", PATH: process.env.PATH },
    encoding: "utf8",
  });
  log(JSON.stringify(r.stdout), r.status, r.signal, JSON.stringify(r.output));
  const a0 = spawnSync("sh", ["-c", "echo $0"], { argv0: "custom", encoding: "utf8" });
  log(JSON.stringify(a0.stdout));
}
const group = (pid) => execSync(`ps -o pgid= -p ${pid}`, { encoding: "utf8" }).trim();
const own = spawnSync("sh", ["-c", "ps -o pgid= -p $$"], { encoding: "utf8" }).stdout.trim();
const apart = spawnSync("sh", ["-c", "ps -o pgid= -p $$"], { encoding: "utf8", detached: true }).stdout.trim();
log("same group", own === group(process.pid), "detached apart", apart !== group(process.pid));
const both = spawnSync("sh", ["-c", "head -c 60 /dev/zero; head -c 60 /dev/zero >&2"], { maxBuffer: 100 });
log("the outputs share one maxBuffer", both.error?.code);
log("maxBuffer 0 has no limit", spawnSync("echo", ["x"], { maxBuffer: 0 }).error);
const timedAt = Date.now();
const timed = spawnSync("sh", ["-c", "sleep 3 & wait"], { timeout: 200 });
log("a timeout ends the run with a grandchild left", timed.error?.code, Date.now() - timedAt < 1500);
