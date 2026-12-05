// path.parse and path.format.
import path from "node:path";

for (const input of ["/home/u/file.txt", "file", "/", "a/b/", ".bashrc", "a.b.c", "./x/y.z"]) {
  console.log(JSON.stringify(path.parse(input)));
}
console.log(
  path.format({ dir: "/a", base: "b.txt" }),
  path.format({ root: "/", name: "n", ext: ".e" }),
  path.format({ name: "n", ext: "e" }),
);
console.log(path.toNamespacedPath("/a/b"));
