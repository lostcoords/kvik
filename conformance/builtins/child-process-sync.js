// node:child_process: run a program and read its output.
import { execFileSync, spawn, spawnSync } from "node:child_process";

const result = spawnSync("echo", ["hello", "world"], { encoding: "utf8" });
console.log(result.status, result.signal, JSON.stringify(result.stdout), JSON.stringify(result.stderr));
console.log(execFileSync("printf", ["%s-%s", "a", "b"], { encoding: "utf8" }));
const missing = spawnSync("definitely-not-a-program-xyz");
console.log(missing.error.code, missing.status);
const failing = spawnSync("sh", ["-c", "echo out; echo err >&2; exit 7"], { encoding: "utf8" });
console.log(failing.status, failing.stdout.trim(), failing.stderr.trim());
const child = spawn("sh", ["-c", "echo async-out; exit 2"]);
let output = "";
child.stdout.on("data", (chunk) => {
  output += chunk;
});
const code = await new Promise((resolve) => child.on("close", resolve));
console.log(code, output.trim());
