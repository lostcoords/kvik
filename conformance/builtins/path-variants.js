// The posix and win32 variants of node:path.
import path from "node:path";
import posix from "node:path/posix";
import win32 from "node:path/win32";

console.log(path.posix === path, posix === path.posix, path.win32 === win32);
console.log(win32.join("C:\\a", "..", "b", "c.txt"), win32.basename("C:\\a\\b.txt"), win32.sep, win32.delimiter);
console.log(win32.resolve("C:\\a", "..\\b"), win32.isAbsolute("C:\\x"), win32.parse("C:\\dir\\f.ext"));
console.log(posix.join("a", "b"), win32.normalize("C:/a//b/../c"), win32.relative("C:\\a\\b", "C:\\a\\c"));
