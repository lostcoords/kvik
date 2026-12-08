// yargs: parse an argument list with options and a command.
import yargs from "yargs";
import { hideBin } from "yargs/helpers";

console.log(JSON.stringify(hideBin(["node", "script", "a", "b"])));
const argv = await yargs(["serve", "--port", "8080", "-v", "--name=x", "extra"])
  .scriptName("tool")
  .command("serve", "start", (builder) => builder.option("port", { type: "number" }))
  .option("v", { alias: "verbose", type: "boolean" })
  .help(false)
  .version(false)
  .parseAsync();
console.log(JSON.stringify(argv));
