// JSON modules: `import ... with { type: "json" }`, and the errors of a wrong or a missing attribute.
import fs from "node:fs";
import path from "node:path";

const folder = fs.mkdtempSync(path.join(process.cwd(), "json-"));
fs.writeFileSync(path.join(folder, "package.json"), '{ "name": "app", "version": "1.2.3", "list": [1, "two"] }');
fs.writeFileSync(path.join(folder, "broken.json"), "{ broken");
fs.writeFileSync(path.join(folder, "lib.mjs"), "export default 1;");

const json = await import(path.join(folder, "package.json"), { with: { type: "json" } });
const again = await import(path.join(folder, "package.json"), { with: { type: "json" } });
console.log(json.default, again === json);

const wrong = [
  ["package.json"],
  ["package.json", { with: { type: "yaml" } }],
  ["package.json", { with: { mode: "json" } }],
  ["package.json", { with: { type: "yaml", mode: "json" } }],
  ["lib.mjs", { with: { type: "json" } }],
  ["broken.json", { with: { type: "json" } }],
];
for (const [name, options] of wrong) {
  try {
    await import(path.join(folder, name), options);
    console.log(name, "no error");
  } catch (error) {
    console.log(name, error.name, error.code, error.message.replaceAll(folder, "<folder>"));
  }
}

try {
  await import("node:fs", { with: { type: "json" } });
} catch (error) {
  console.log("node:fs", error.name, error.code, error.message);
}
