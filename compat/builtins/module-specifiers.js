// Built-in module specifiers and the identity of their exports.

import { Buffer as NodeBuffer } from "node:buffer";
import * as fsNamespace from "node:fs";
import fs, { readFileSync } from "node:fs";
import fsp from "node:fs/promises";
import path, * as pathNamespace from "node:path";

console.log(fs === fsNamespace.default, readFileSync === fs.readFileSync, fs.promises === fsp);
console.log(path === pathNamespace.default, path.join === pathNamespace.join);
console.log(NodeBuffer === Buffer, typeof fs.readFileSync, typeof fsp.readFile);
console.log(
  [
    "basename",
    "dirname",
    "extname",
    "join",
    "normalize",
    "parse",
    "format",
    "posix",
    "relative",
    "resolve",
    "sep",
    "win32",
  ].filter((name) => !(name in path)),
);
const dynamic = await import("node:path");
console.log(dynamic.default === path, dynamic.join === path.join);
console.log(Object.prototype.toString.call(fsNamespace), Object.keys(fsNamespace).includes("default"));
