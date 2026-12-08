// tar: create an archive of a folder and extract it.
import fs from "node:fs";
import * as tar from "tar";

fs.mkdirSync("in/sub", { recursive: true });
fs.writeFileSync("in/a.txt", "alpha");
fs.writeFileSync("in/sub/b.txt", "beta");
await tar.create({ file: "out.tgz", gzip: true, cwd: "in", portable: true }, ["a.txt", "sub"]);
const names = [];
await tar.list({ file: "out.tgz", onReadEntry: (entry) => names.push(entry.path) });
console.log(JSON.stringify(names.sort()));
fs.mkdirSync("out");
await tar.extract({ file: "out.tgz", cwd: "out" });
console.log(fs.readFileSync("out/a.txt", "utf8"), fs.readFileSync("out/sub/b.txt", "utf8"));
