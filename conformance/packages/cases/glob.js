// glob: find files with a pattern.
import fs from "node:fs";
import { glob, globSync } from "glob";

fs.mkdirSync("src/sub", { recursive: true });
for (const name of ["a.js", "b.ts", "src/c.js", "src/sub/d.js"]) fs.writeFileSync(name, "");
console.log(JSON.stringify((await glob("**/*.js")).sort()), JSON.stringify(globSync("src/*", { posix: true }).sort()));
console.log(JSON.stringify(globSync("**/*.{js,ts}", { ignore: "src/**" }).sort()));
