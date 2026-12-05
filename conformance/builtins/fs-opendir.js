// Iterate a folder through opendir.
import fs from "node:fs";
import fsp from "node:fs/promises";

fs.writeFileSync("one.txt", "1");
fs.writeFileSync("two.txt", "2");
const names = [];
for await (const entry of await fsp.opendir(".")) names.push(entry.name);
console.log(JSON.stringify(names.sort()));
