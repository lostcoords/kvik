// An ES module imports CommonJS files: default, the names that the lexer finds, re-exports, and `module.exports`.
import { mkdirSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const here = pathToFileURL(`${process.cwd()}/`);

mkdirSync("lib", { recursive: true });
writeFileSync("lib/package.json", "{}");
writeFileSync(
  "lib/plain.js",
  `exports.a = 1;
exports["b"] = 2;
Object.defineProperty(exports, "c", { enumerable: true, get: function () { return inner.c; } });
var inner = { c: 3 };
exports.missing = undefined;
delete exports.missing;
module.exports.later = "later";`,
);
writeFileSync(
  "lib/transpiled.js",
  `"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.default = "the default";
exports.named = "named";
__exportStar(require("./star.js"), exports);
function __exportStar(m, e) { for (var k in m) if (k !== "default" && !Object.prototype.hasOwnProperty.call(e, k)) e[k] = m[k]; }`,
);
writeFileSync("lib/star.js", `module.exports = { fromStar, other: fromStar }; function fromStar() { return "star"; }`);
writeFileSync("lib/function.cjs", `module.exports = function hello() { return "hello"; }; module.exports.extra = 1;`);
writeFileSync("lib/reexport.cjs", `module.exports = require("./plain.js");`);
writeFileSync("lib/primitive.cjs", "module.exports = 42;");

const plain = await import(new URL("./lib/plain.js", here));
console.log(
  JSON.stringify(Object.keys(plain)),
  plain.a,
  plain.b,
  plain.c,
  plain.later,
  plain.default === plain["module.exports"],
);
console.log("missing" in plain, plain.missing);

const transpiled = await import(new URL("./lib/transpiled.js", here));
console.log(
  JSON.stringify(Object.keys(transpiled)),
  transpiled.default.default,
  transpiled.named,
  transpiled.fromStar(),
);

const fn = await import(new URL("./lib/function.cjs", here));
console.log(typeof fn.default, fn.default(), fn.extra, JSON.stringify(Object.keys(fn)));

const reexport = await import(new URL("./lib/reexport.cjs", here));
console.log(JSON.stringify(Object.keys(reexport)), reexport.default === plain.default);

const primitive = await import(new URL("./lib/primitive.cjs", here));
console.log(primitive.default, JSON.stringify(Object.keys(primitive)));
