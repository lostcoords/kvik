// Create and remove trees.
import fs from "node:fs";

console.log(fs.mkdirSync("a/b/c", { recursive: true }).endsWith("/a"));
console.log(fs.mkdirSync("a/b/c", { recursive: true }));
console.log(fs.mkdirSync("single"));
fs.writeFileSync("a/b/c/f.txt", "x");
fs.rmSync("a", { recursive: true });
console.log(fs.existsSync("a"));
fs.rmSync("missing", { force: true });
fs.rmSync("missing", { recursive: true, force: true });
fs.rmdirSync("single");
console.log(fs.existsSync("single"));
fs.mkdirSync("e");
try {
  fs.rmSync("e");
} catch (error) {
  console.log(error.code);
}
console.log(fs.existsSync("e"));
