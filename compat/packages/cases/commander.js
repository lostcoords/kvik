// commander: define options and a subcommand, parse an argument list.
import { Command } from "commander";

const program = new Command();
program
  .name("tool")
  .description("A tool")
  .version("1.2.3")
  .option("-d, --debug", "debug output")
  .option("-n, --number <n>", "a number", Number, 5);
program
  .command("greet <name>")
  .option("--shout", "uppercase")
  .action((name, options) => {
    console.log("greet", name, JSON.stringify(options));
  });
program.exitOverride();
program.parse(["greet", "world", "--shout", "-d", "-n", "7"], { from: "user" });
console.log(JSON.stringify(program.opts()));
console.log(program.helpInformation());
try {
  program.parse(["--unknown"], { from: "user" });
} catch (error) {
  console.log(error.code, error.exitCode);
}
