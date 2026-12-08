// picocolors: wrap text in styles, and the color support flag.
import pc from "picocolors";

const colors = pc.createColors(true);
console.log(
  JSON.stringify(colors.red("red")),
  JSON.stringify(colors.bold(colors.cyan("x"))),
  JSON.stringify(colors.bgYellow("y")),
);
console.log(pc.isColorSupported, JSON.stringify(pc.red("env decides")));
