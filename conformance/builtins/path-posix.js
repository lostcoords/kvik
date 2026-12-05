// The functions of node:path on POSIX paths.
import path from "node:path";

const inputs = [
  "",
  ".",
  "..",
  "/",
  "a",
  "a/b",
  "/a/b/",
  "a//b",
  "./a/../b",
  "../a",
  "/a/./b/..",
  "a/b/c.txt",
  ".hidden",
  "x.tar.gz",
  "/a/b/..",
];
for (const input of inputs) {
  console.log(
    JSON.stringify(input),
    JSON.stringify(path.normalize(input)),
    JSON.stringify(path.dirname(input)),
    JSON.stringify(path.basename(input)),
    JSON.stringify(path.extname(input)),
    path.isAbsolute(input),
  );
}
console.log(path.join("a", "b", "..", "c"), path.join("/a", "../../b"), path.join(), path.join("", ""));
console.log(path.resolve("/a/b", "../c"), path.resolve("/a", "/b", "c"), path.resolve("/"));
console.log(path.basename("/a/b.txt", ".txt"), path.basename("/a/b.txt", "b.txt"), path.basename("a/b/"));
console.log(
  path.relative("/a/b/c", "/a/d"),
  JSON.stringify(path.relative("/a", "/a")),
  path.relative("/a/b", "/a/b/c/d"),
);
console.log(path.sep, path.delimiter);
