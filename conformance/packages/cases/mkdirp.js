// mkdirp: create nested folders.
import fs from "node:fs";
import { mkdirp, mkdirpSync } from "mkdirp";

const first = await mkdirp("a/b/c");
console.log(first.endsWith("/a"), fs.statSync("a/b/c").isDirectory(), await mkdirp("a/b/c"));
console.log(mkdirpSync("x/y").endsWith("/x"), fs.existsSync("x/y"));
