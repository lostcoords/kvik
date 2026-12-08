// Stat files, folders, and links.
import fs from "node:fs";

fs.writeFileSync("f.txt", "12345");
fs.mkdirSync("dir");
fs.symlinkSync("f.txt", "link");
const file = fs.statSync("f.txt");
console.log(file.isFile(), file.isDirectory(), file.isSymbolicLink(), file.size);
console.log(typeof file.mtimeMs, file.mtime instanceof Date, typeof file.mode, (file.mode & 0o17_0000) === 0o10_0000);
const dir = fs.statSync("dir");
console.log(dir.isFile(), dir.isDirectory());
const link = fs.lstatSync("link");
console.log(link.isSymbolicLink(), link.isFile());
console.log(fs.statSync("link").isFile());
console.log(fs.readlinkSync("link"));
console.log(fs.statSync("missing", { throwIfNoEntry: false }));
console.log(fs.lstatSync("missing", { throwIfNoEntry: false }));
