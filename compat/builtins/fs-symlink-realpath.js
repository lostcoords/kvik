// Symbolic links and real paths, relative to the working folder.
import fs from "node:fs";
import path from "node:path";

fs.mkdirSync("real/inner", { recursive: true });
fs.symlinkSync("real", "alias");
const work = fs.realpathSync(".");
console.log(path.relative(work, fs.realpathSync("alias/inner")));
console.log(path.relative(work, fs.realpathSync.native("alias")));
console.log(fs.readlinkSync("alias"));
console.log(fs.lstatSync("alias").isSymbolicLink(), fs.statSync("alias").isDirectory());
fs.unlinkSync("alias");
console.log(fs.existsSync("alias"), fs.existsSync("real"));
