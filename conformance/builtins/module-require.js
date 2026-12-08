// require from createRequire: the module wrapper, the cache, JSON, cycles, require of an ES module, and its errors.
import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";

mkdirSync("cjs", { recursive: true });
writeFileSync("cjs/package.json", `{ "type": "commonjs" }`);
writeFileSync(
  "cjs/wrapper.js",
  `#!/usr/bin/env node
module.exports = {
  filename: require("path").basename(__filename),
  dirname: require("path").basename(__dirname),
  sameExports: this === exports && module.exports === exports,
  id: module.id === __filename,
  loaded: module.loaded,
  main: require.main,
  arguments: arguments.length,
};`,
);
writeFileSync("cjs/data.json", `{ "answer": 42 }`);
writeFileSync("cjs/bad.json", "{ nope }");
writeFileSync(
  "cjs/a.js",
  `exports.done = false; const b = require("./b.js"); exports.fromB = b.sawA; exports.done = true;`,
);
writeFileSync("cjs/b.js", `exports.sawA = require("./a.js").done;`);
writeFileSync("cjs/count.js", "globalThis.loads = (globalThis.loads ?? 0) + 1; module.exports = globalThis.loads;");
writeFileSync("cjs/throws.js", `throw new Error("boom");`);
writeFileSync("cjs/esm.mjs", `export const named = 1; export default "default";`);
writeFileSync("cjs/esm-exports.mjs", `const value = { custom: true }; export { value as "module.exports" };`);
writeFileSync("cjs/tla.mjs", "await 0; export const x = 1;");
writeFileSync("cjs/missing.js", `require("./nowhere");`);
writeFileSync("cjs/cycle.mjs", `import "./cycle.cjs"; export const done = true;`);
writeFileSync("cjs/cycle.cjs", `try { require("./cycle.mjs"); } catch (error) { console.log("cycle", error.code); }`);

const require = createRequire(`${process.cwd()}/`);
console.log(JSON.stringify(require("./cjs/wrapper.js")));
console.log(require("./cjs/data.json").answer, require("./cjs/data.json") === require("./cjs/data.json"));
try {
  require("./cjs/bad.json");
} catch (error) {
  console.log(error.name, error.message.startsWith(require.resolve("./cjs/bad.json")));
}
console.log(JSON.stringify(require("./cjs/a.js")));
console.log(require("./cjs/count.js"), require("./cjs/count.js"), require.resolve("./cjs/count.js") in require.cache);
delete require.cache[require.resolve("./cjs/count.js")];
console.log(require("./cjs/count.js"));
for (let i = 0; i < 2; i++) {
  try {
    require("./cjs/throws.js");
  } catch (error) {
    console.log(error.message, require.resolve("./cjs/throws.js") in require.cache);
  }
}
const esm = require("./cjs/esm.mjs");
console.log(Object.prototype.toString.call(esm), esm.named, esm.default, esm.__esModule);
console.log(JSON.stringify(require("./cjs/esm-exports.mjs")));
try {
  require("./cjs/tla.mjs");
} catch (error) {
  console.log(error.code);
}
try {
  require("./cjs/missing.js");
} catch (error) {
  console.log(error.code, error.message.split("\n")[0], error.requireStack.length);
}
require("./cjs/cycle.mjs");
try {
  require("node:nope");
} catch (error) {
  console.log(error.code, error.message);
}
console.log(require("fs") === require("node:fs"), require.resolve("fs"), require.resolve("node:path"));
