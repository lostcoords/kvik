// globby: match files with patterns and a negation.
import fs from "node:fs";
import { globby, isDynamicPattern } from "globby";

fs.mkdirSync("src/sub", { recursive: true });
for (const name of ["a.js", "b.ts", "src/c.js", "src/sub/d.js", "src/sub/e.txt"]) fs.writeFileSync(name, "");
console.log(JSON.stringify((await globby(["**/*.js", "!src/sub"])).sort()));
console.log(JSON.stringify((await globby("src/**", { onlyFiles: false })).sort()));
console.log(isDynamicPattern("*.js"), isDynamicPattern("a.js"));
