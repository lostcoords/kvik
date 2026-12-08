// fast-glob: match files, with options.
import fs from "node:fs";
import fg from "fast-glob";

fs.mkdirSync("src/sub", { recursive: true });
for (const name of ["a.js", "b.ts", "src/c.js", "src/sub/d.js", ".hidden.js"]) fs.writeFileSync(name, "");
console.log(JSON.stringify((await fg(["**/*.js"])).sort()));
console.log(
  JSON.stringify(fg.sync("*.js", { dot: true }).sort()),
  JSON.stringify(fg.sync("src/*", { onlyDirectories: true })),
);
console.log(
  JSON.stringify(fg.sync("**/*.js", { deep: 1, ignore: ["a.js"] })),
  fg.isDynamicPattern("*"),
  JSON.stringify(fg.escapePath("a(b)")),
);
