// node:child_process: the environment and the folder of an async child, and the errors of a start that fails.
import { spawn } from "node:child_process";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

const log = (...a) => console.log(...a);
const run = (command, args, options) =>
  new Promise((resolve) => {
    let out = "";
    const c = spawn(command, args, options);
    c.stdout?.setEncoding("utf8");
    c.stdout?.on("data", (d) => (out += d));
    c.on("error", (e) => resolve(["error", e.code, e.syscall, e.path]));
    c.on("close", (code) => resolve(["close", code, out]));
  });
const folder = mkdtempSync(path.join(tmpdir(), "kvik-env-"));
try {
  process.env.KVIK_CONFORMANCE_LATE = "late";
  log(JSON.stringify(await run("sh", ["-c", "echo $KVIK_CONFORMANCE_LATE"])));
  log(JSON.stringify(await run("/bin/sh", ["-c", "echo ${HOME:-none} $A"], { env: { A: "1" } })));
  log(JSON.stringify(await run("pwd", [], { cwd: folder })).includes("kvik-env-"));
  log(JSON.stringify(await run("pwd", [], { cwd: path.join(folder, "none") })).replaceAll(folder, "<folder>"));
  writeFileSync(path.join(folder, "plain"), "");
  chmodSync(path.join(folder, "plain"), 0o644);
  log(JSON.stringify(await run(path.join(folder, "plain"), [])).replaceAll(folder, "<folder>"));
} finally {
  delete process.env.KVIK_CONFORMANCE_LATE;
  rmSync(folder, { recursive: true, force: true });
}
