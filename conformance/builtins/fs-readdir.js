// List folders, with names, types, and recursion.
import fs from "node:fs";

fs.mkdirSync("tree/sub/deep", { recursive: true });
fs.writeFileSync("tree/b.txt", "b");
fs.writeFileSync("tree/a.txt", "a");
fs.writeFileSync("tree/sub/c.txt", "c");
fs.writeFileSync("tree/sub/deep/d.txt", "d");
console.log(JSON.stringify(fs.readdirSync("tree").sort()));
const entries = fs.readdirSync("tree", { withFileTypes: true }).sort((x, y) => (x.name < y.name ? -1 : 1));
for (const entry of entries) console.log(entry.name, entry.isFile(), entry.isDirectory(), entry.isSymbolicLink());
console.log(JSON.stringify(fs.readdirSync("tree", { recursive: true }).sort()));
console.log(fs.readdirSync("tree/sub", "buffer").length);
