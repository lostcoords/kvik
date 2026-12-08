// cross-spawn: spawn a program like child_process.
import { spawn, spawnSync } from "cross-spawn";

const result = spawnSync("echo", ["cross", "spawn"], { encoding: "utf8" });
console.log(result.status, JSON.stringify(result.stdout));
const child = spawn("sh", ["-c", "echo async; exit 1"]);
let output = "";
child.stdout.on("data", (chunk) => {
  output += chunk;
});
console.log(await new Promise((resolve) => child.on("close", resolve)), JSON.stringify(output));
