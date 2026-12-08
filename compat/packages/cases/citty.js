// citty: define a command and run it with arguments.
import { defineCommand, parseArgs, renderUsage, runMain } from "citty";

const command = defineCommand({
  meta: { name: "tool", description: "A tool" },
  args: {
    name: { type: "positional", required: true },
    loud: { type: "boolean", alias: "l" },
    times: { type: "string", default: "1" },
  },
  run({ args }) {
    console.log("run", JSON.stringify(args));
  },
});
await runMain(command, { rawArgs: ["world", "-l", "--times", "3"] });
console.log(JSON.stringify(parseArgs(["--a", "1", "x"], { a: { type: "string" } })));
console.log(await renderUsage(command));
