// rimraf: remove a tree.
import fs from "node:fs";
import { rimraf, rimrafSync } from "rimraf";

fs.mkdirSync("tree/deep", { recursive: true });
fs.writeFileSync("tree/deep/f", "x");
console.log(await rimraf("tree"), fs.existsSync("tree"));
fs.mkdirSync("again/x", { recursive: true });
console.log(rimrafSync("again"), fs.existsSync("again"), await rimraf("missing"));
