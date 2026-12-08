// File modes and access checks.
import fs from "node:fs";

fs.writeFileSync("m.txt", "x", { mode: 0o600 });
console.log((fs.statSync("m.txt").mode & 0o777).toString(8));
fs.chmodSync("m.txt", 0o644);
console.log((fs.statSync("m.txt").mode & 0o777).toString(8));
fs.accessSync("m.txt", fs.constants.R_OK);
console.log(fs.constants.F_OK, fs.constants.R_OK, fs.constants.W_OK, fs.constants.X_OK);
const when = new Date("2020-01-02T03:04:05Z");
fs.utimesSync("m.txt", when, when);
console.log(fs.statSync("m.txt").mtime.toISOString());
