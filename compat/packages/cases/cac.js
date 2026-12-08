// cac: parse a command line with a command and options.
import { cac } from "cac";

const cli = cac("tool");
cli.option("--type <type>", "type").option("-f, --force", "force");
cli
  .command("build <entry>", "build it")
  .option("--minify", "minify")
  .action((entry, options) => {
    console.log("build", entry, JSON.stringify(options));
  });
const parsed = cli.parse(["node", "tool", "build", "main.js", "--minify", "--type", "x", "-f"], { run: true });
console.log(JSON.stringify(parsed.args), JSON.stringify(parsed.options));
