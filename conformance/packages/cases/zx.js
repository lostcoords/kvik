// zx: run shell commands with a template literal.
import { $ } from "zx";

$.verbose = false;
const output = await $`echo hello zx`;
console.log(JSON.stringify(output.stdout), output.exitCode);
const failed = await $`sh -c 'exit 5'`.nothrow();
console.log(failed.exitCode);
const quoted = await $`echo ${"a b; c"}`;
console.log(JSON.stringify(quoted.stdout.trim()));
