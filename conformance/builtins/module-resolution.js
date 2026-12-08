// Packages of node_modules: exports with the import and require conditions, imports, self-reference, main, links,
// the format of a file of a package with no type, and the errors of Node.
import { mkdirSync, symlinkSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const write = (path, text) => {
  mkdirSync(path.slice(0, path.lastIndexOf("/")), { recursive: true });
  writeFileSync(path, text);
};
write("package.json", JSON.stringify({ name: "app", type: "module", imports: { "#internal": "./internal.js" } }));
write("internal.js", `export const internal = "internal";`);
write(
  "node_modules/dual/package.json",
  JSON.stringify({
    name: "dual",
    exports: {
      ".": { import: "./esm.mjs", require: "./cjs.cjs" },
      "./feature": "./feature.js",
      "./package.json": "./package.json",
    },
  }),
);
write("node_modules/dual/esm.mjs", `export const kind = "import";`);
write("node_modules/dual/cjs.cjs", `exports.kind = "require";`);
write("node_modules/dual/feature.js", "exports.feature = true;");
write("node_modules/dual/hidden.js", "exports.hidden = true;");
write("node_modules/legacy/package.json", JSON.stringify({ name: "legacy", main: "lib/main" }));
write("node_modules/legacy/lib/main.js", `module.exports = { legacy: true, self: require("legacy/lib/other") };`);
write("node_modules/legacy/lib/other.js", `module.exports = "other";`);
write("node_modules/detected/package.json", JSON.stringify({ name: "detected", main: "index.js" }));
write("node_modules/detected/index.js", `export const detected = import.meta.url.endsWith("index.js");`);
write("store/linked/package.json", JSON.stringify({ name: "linked", main: "index.js" }));
write("store/linked/index.js", `module.exports = { linked: __filename.includes("/store/") };`);
symlinkSync("../store/linked", "node_modules/linked");

write(
  "main.js",
  `import { createRequire } from "node:module";
const dual = await import("dual");
const require = createRequire(import.meta.url);
console.log(dual.kind, require("dual").kind, (await import("dual/feature")).feature, require("dual/package.json").name);
console.log((await import("#internal")).internal);
console.log(JSON.stringify((await import("legacy")).default), (await import("detected")).detected);
console.log((await import("linked")).default.linked, (await import("linked")) === (await import("./store/linked/index.js")));

for (const name of ["dual/hidden.js", "nope", "./nope.js", "#nope"]) {
  try {
    await import(name);
  } catch (error) {
    console.log(error.code, error.message.replace(process.cwd(), "<cwd>"));
  }
}
try {
  require("dual/hidden.js");
} catch (error) {
  console.log(error.code, error.message.replace(process.cwd(), "<cwd>"));
}
`,
);
await import(pathToFileURL(`${process.cwd()}/main.js`));

write("notes.txt", "plain text");
write("data.json", `{ "list": [1, 2], "text": "x" }`);
write(
  "json.js",
  `import data from "./data.json" with { type: "json" };
console.log(JSON.stringify(data), (await import("./data.json", { with: { type: "json" } })).default === data);
for (const [name, options] of [["./notes.txt"], ["./data.json"], ["./internal.js", { with: { type: "json" } }], ["node:fs", { with: { type: "json" } }]]) {
  try {
    await import(name, options);
  } catch (error) {
    console.log(error.name, error.code, error.message.replace(process.cwd(), "<cwd>"));
  }
}
`,
);
await import(pathToFileURL(`${process.cwd()}/json.js`));
