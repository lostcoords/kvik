// node:module createRequire loads built-ins and CommonJS from an ES module.
import { builtinModules, createRequire, isBuiltin } from "node:module";

const require = createRequire(import.meta.url);
console.log(require("node:path") === require("path"), typeof require("fs").readFileSync, typeof require.resolve);
console.log(builtinModules.includes("fs"), isBuiltin("node:fs"), isBuiltin("nope"));
try {
  require("./does-not-exist.cjs");
} catch (error) {
  console.log(error.code);
}
