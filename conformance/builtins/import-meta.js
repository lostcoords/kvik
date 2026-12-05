// import.meta in a module on disk.
import path from "node:path";
import { fileURLToPath } from "node:url";

console.log(path.basename(import.meta.url), path.basename(import.meta.filename), path.basename(import.meta.dirname));
console.log(
  fileURLToPath(import.meta.url) === import.meta.filename,
  path.dirname(import.meta.filename) === import.meta.dirname,
);
console.log(import.meta.url.startsWith("file:///"), path.isAbsolute(import.meta.dirname));
