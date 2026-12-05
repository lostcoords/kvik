// Rename, copy, and unlink files.
import fs from "node:fs";

fs.writeFileSync("one", "1");
fs.renameSync("one", "two");
console.log(fs.existsSync("one"), fs.readFileSync("two", "utf8"));
fs.copyFileSync("two", "three");
console.log(fs.readFileSync("three", "utf8"));
fs.writeFileSync("three", "3");
try {
  fs.copyFileSync("two", "three", fs.constants.COPYFILE_EXCL);
} catch (error) {
  console.log(error.code);
}
fs.unlinkSync("two");
console.log(fs.existsSync("two"));
fs.mkdirSync("src/inner", { recursive: true });
fs.writeFileSync("src/inner/f", "f");
fs.cpSync("src", "dst", { recursive: true });
console.log(fs.readFileSync("dst/inner/f", "utf8"));
