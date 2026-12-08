// tinyglobby: match files with patterns.
import fs from "node:fs";
import { glob, globSync } from "tinyglobby";

fs.mkdirSync("src/sub", { recursive: true });
for (const name of ["a.js", "b.ts", "src/c.js", "src/sub/d.js"]) fs.writeFileSync(name, "");
console.log(
  JSON.stringify((await glob(["**/*.js", "!src/sub/**"])).sort()),
  JSON.stringify(globSync("src/*", { onlyDirectories: true })),
);
