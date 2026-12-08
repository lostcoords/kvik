// chalk: styles, with the color level forced on.
import { Chalk } from "chalk";

const chalk = new Chalk({ level: 3 });
console.log(
  JSON.stringify(chalk.red("red")),
  JSON.stringify(chalk.bold.underline.green("both")),
  JSON.stringify(chalk.rgb(1, 2, 3)("rgb")),
);
console.log(JSON.stringify(chalk.hex("#ff8800").bgBlue("hex")), JSON.stringify(chalk.red("a", chalk.blue("b"), "c")));
console.log(JSON.stringify(new Chalk({ level: 0 }).red("plain")), new Chalk({ level: 1 }).level);
