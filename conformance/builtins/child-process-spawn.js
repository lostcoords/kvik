// node:child_process: the events of a child, a failed start, its pipes, and kill.
import { spawn } from "node:child_process";

const log = (...a) => console.log(...a);
const ev = (child) => new Promise((r) => child.on("close", (...a) => r(a)));
{
  const order = [];
  const c = spawn("sh", ["-c", "echo hi; echo err >&2; exit 3"]);
  for (const e of ["spawn", "exit", "close", "error"]) c.on(e, (...a) => order.push([e, ...a]));
  c.stdout.on("data", (d) => order.push(["out", String(d)]));
  c.stderr.on("data", (d) => order.push(["err", String(d)]));
  await ev(c);
  log(
    JSON.stringify(order),
    typeof c.pid,
    c.exitCode,
    c.signalCode,
    c.killed,
    c.spawnfile,
    JSON.stringify(c.spawnargs),
  );
}
{
  const order = [];
  const c = spawn("nope-xyz-cmd", ["a"]);
  for (const e of ["spawn", "exit", "close", "error"])
    c.on(e, (...a) =>
      order.push([
        e,
        ...a.map((x) =>
          x instanceof Error ? [x.message, x.code, x.errno, x.syscall, x.path, JSON.stringify(x.spawnargs)] : x,
        ),
      ]),
    );
  await new Promise((r) => setTimeout(r, 50));
  log(JSON.stringify(order), c.pid, c.exitCode);
}
{
  const c = spawn("cat");
  let out = "";
  c.stdout.setEncoding("utf8");
  c.stdout.on("data", (d) => (out += d));
  c.stdin.write("abc");
  c.stdin.end("def");
  log(JSON.stringify(await ev(c)), out);
}
{
  const c = spawn("sleep", ["5"]);
  const r = ev(c);
  log(c.kill(), c.killed);
  const exit = new Promise((res) => c.on("exit", (...a) => res(a)));
  log(JSON.stringify(await exit), JSON.stringify(await r), c.kill(), c.exitCode, c.signalCode);
}
const piped = spawn("echo", ["piped-to-stdout"]);
piped.stdout.pipe(process.stdout);
await ev(piped);
const late = spawn("sh", ["-c", "exit 0"]);
await ev(late);
late.stdin.on("error", (error) => log("stdin error", error.code, error.syscall));
late.stdin.write("late");
await new Promise((resolve) => setTimeout(resolve, 50));
const unreferenced = spawn("sleep", ["3"], { stdio: "ignore" });
unreferenced.unref();
const started = Date.now();
process.on("exit", () => log("ended before the child", Date.now() - started < 1000));
const failed = spawn("nope-xyz-streams");
log("streams of a failed start", failed.stdin !== null, failed.stdout !== null, failed.stderr !== null);
failed.stdout.on("data", () => {});
log("error of a failed start", (await new Promise((resolve) => failed.on("error", resolve))).code);
const numbers = spawn("echo", [1, true, null]);
let echoed = "";
numbers.stdout.on("data", (chunk) => {
  echoed += chunk;
});
await ev(numbers);
log("arguments that are no strings", echoed.trim());
const blocked = spawn("sleep", ["2"], { stdio: ["pipe", "ignore", "ignore"] });
blocked.stdin.on("error", () => {});
blocked.stdin.write(Buffer.alloc(8 * 1024 * 1024));
const destroyedAt = Date.now();
setTimeout(() => blocked.stdin.destroy(), 100);
await new Promise((resolve) => blocked.stdin.on("close", resolve));
log("a destroyed stdin closes during a blocked write", Date.now() - destroyedAt < 1000);
blocked.kill();
