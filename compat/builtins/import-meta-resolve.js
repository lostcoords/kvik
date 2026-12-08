// import.meta.resolve of a built-in and of a relative file.
import path from "node:path";

console.log(
  typeof import.meta.resolve,
  import.meta.resolve("node:fs"),
  path.basename(import.meta.resolve("./import-meta.js")),
);
