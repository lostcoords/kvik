// Low-level file descriptors: open, read, write, close.
import fs from "node:fs";

const fd = fs.openSync("fd.txt", "w+");
console.log(typeof fd);
console.log(fs.writeSync(fd, "hello world"));
console.log(fs.writeSync(fd, Buffer.from("!!"), 0, 2, 11));
const buffer = Buffer.alloc(5);
console.log(fs.readSync(fd, buffer, 0, 5, 6), buffer.toString());
console.log(fs.fstatSync(fd).size);
fs.ftruncateSync(fd, 5);
console.log(fs.fstatSync(fd).size);
fs.closeSync(fd);
console.log(fs.readFileSync("fd.txt", "utf8"));
try {
  fs.closeSync(fd);
} catch (error) {
  console.log(error.code, error.syscall);
}
