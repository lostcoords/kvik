import { execFile } from "node:child_process";
import { promisify } from "node:util";
const run = promisify(execFile);
let total = 0;
for (let i = 0; i < 20; i++) total += (await run("/bin/echo", ["hi"])).stdout.length;
console.log(total);
