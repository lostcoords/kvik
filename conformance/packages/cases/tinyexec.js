// tinyexec: run a program and read its output.
import { x } from "tinyexec";

const result = await x("echo", ["hello", "tinyexec"]);
console.log(JSON.stringify(result.stdout), result.exitCode);
const failing = await x("sh", ["-c", "echo err >&2; exit 4"]);
console.log(failing.exitCode, JSON.stringify(failing.stderr));
