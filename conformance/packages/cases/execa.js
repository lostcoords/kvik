// execa: run a program and read its output.
import { execa, execaSync } from "execa";

const result = await execa("echo", ["hello", "execa"]);
console.log(JSON.stringify(result.stdout), result.exitCode, result.failed, result.command);
console.log(execaSync("printf", ["%s", "sync"]).stdout);
const failure = await execa("sh", ["-c", "echo out; echo err >&2; exit 3"], { reject: false });
console.log(failure.exitCode, failure.stdout, failure.stderr, failure.failed);
try {
  await execa("sh", ["-c", "exit 2"]);
} catch (error) {
  console.log(error.exitCode, error.shortMessage);
}
console.log((await execa("cat", { input: "from stdin" })).stdout);
