// ansi-colors: styles with colors enabled.
import colors from "ansi-colors";

colors.enabled = true;
console.log(
  JSON.stringify(colors.red("red")),
  JSON.stringify(colors.bold.green("x")),
  JSON.stringify(colors.stripColor(colors.blue("b"))),
);
console.log(
  JSON.stringify(colors.unstyle(colors.yellow("y"))),
  colors.hasColor(colors.red("r")),
  colors.hasColor("plain"),
);
