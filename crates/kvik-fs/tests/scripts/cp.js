import fs from "node:fs";
import * as promises from "node:fs/promises";
const base = fs.realpathSync(FOLDER);
const at = (name) => `${base}/${name}`;
fs.mkdirSync(at("tree/sub"), { recursive: true });
fs.writeFileSync(at("file"), "hello");
fs.writeFileSync(at("tree/sub/leaf"), "leaf");
fs.writeFileSync(at("tree/top"), "top");
const show = (error) => {
  const info = error.info === undefined ? "" : ` info=${JSON.stringify(error.info).replaceAll(base, "~")}`;
  return `${error.name} ${error.code} ${error.message.replaceAll(base, "~")} | ${Object.keys(error).filter((key) => key !== "stack").join(",")} ${error.errno} ${error.syscall} ${error.path?.replace(base, "~")}${info}`;
};
const lines = [];
const sync = (label, run) => {
  try {
    run();
    lines.push(`${label}: ok`);
  } catch (error) {
    lines.push(`${label}: ${show(error)}`);
  }
};
const later = async (label, run) => {
  try {
    await run();
    lines.push(`${label}: ok`);
  } catch (error) {
    lines.push(`${label}: ${show(error)}`);
  }
};

sync("sync same file", () => fs.cpSync(at("file"), at("file")));
lines.push(fs.readFileSync(at("file"), "utf8"));
sync("sync same dir", () => fs.cpSync(at("tree"), at("tree"), { recursive: true }));
sync("sync into itself", () => fs.cpSync(at("tree"), at("tree/sub/in"), { recursive: true }));
sync("sync dir to file", () => fs.cpSync(at("tree"), at("file"), { recursive: true }));
sync("sync file to dir", () => fs.cpSync(at("file"), at("tree"), { recursive: true }));
sync("sync dir without recursive", () => fs.cpSync(at("tree"), at("copy")));
sync("sync missing", () => fs.cpSync(at("none"), at("copy")));
lines.push(`created nothing: ${fs.existsSync(at("copy"))} ${fs.existsSync(at("tree/sub/in"))}`);
sync("sync filter promise", () => fs.cpSync(at("file"), at("copy"), { filter: async () => true }));
sync("sync filter skips", () => fs.cpSync(at("tree"), at("filtered"), { recursive: true, filter: (name) => !name.endsWith("sub") }));
lines.push(fs.readdirSync(at("filtered"), { recursive: true }).join(" "));
sync("sync exists with errorOnExist", () => {
  fs.cpSync(at("file"), at("second"));
  fs.cpSync(at("file"), at("second"), { force: false, errorOnExist: true });
});
sync("sync keeps without force", () => fs.cpSync(at("tree/top"), at("second"), { force: false }));
lines.push(fs.readFileSync(at("second"), "utf8"));
sync("sync copyFile same", () => fs.copyFileSync(at("file"), at("file")));
lines.push(fs.readFileSync(at("file"), "utf8"));

await later("async same file", () => promises.cp(at("file"), at("file")));
lines.push(fs.readFileSync(at("file"), "utf8"));
await later("async same dir", () => promises.cp(at("tree"), at("tree"), { recursive: true }));
await later("async into itself", () => promises.cp(at("tree"), at("tree/sub/in"), { recursive: true }));
await later("async dir to file", () => promises.cp(at("tree"), at("file"), { recursive: true }));
await later("async file to dir", () => promises.cp(at("file"), at("tree"), { recursive: true }));
await later("async dir without recursive", () => promises.cp(at("tree"), at("copy2")));
await later("async missing", () => promises.cp(at("none"), at("copy2")));
lines.push(`created nothing: ${fs.existsSync(at("copy2"))} ${fs.existsSync(at("tree/sub/in"))}`);
await later("async exists with errorOnExist", () => promises.cp(at("file"), at("second"), { force: false, errorOnExist: true }));
await later("async tree", () => promises.cp(at("tree"), at("tree2"), { recursive: true }));
lines.push(fs.readdirSync(at("tree2"), { recursive: true }).join(" "));
await later("async filter", () => promises.cp(at("tree"), at("tree3"), { recursive: true, filter: async (name) => !name.endsWith("top") }));
lines.push(fs.readdirSync(at("tree3"), { recursive: true }).join(" "));
await later("callback same", () => new Promise((resolve, reject) => fs.cp(at("file"), at("file"), (error) => (error ? reject(error) : resolve()))));
lines.push(fs.readFileSync(at("file"), "utf8"));
fs.symlinkSync("top", at("tree/link"));
fs.cpSync(at("tree"), at("tree4"), { recursive: true });
lines.push(`link ${fs.readlinkSync(at("tree4/link")).replace(base, "~")}`);
fs.cpSync(at("tree"), at("tree5"), { recursive: true, verbatimSymlinks: true });
lines.push(`verbatim ${fs.readlinkSync(at("tree5/link"))}`);
fs.chmodSync(at("tree/top"), 0o640);
fs.cpSync(at("tree"), at("tree6"), { recursive: true });
lines.push(`mode ${(fs.statSync(at("tree6/top")).mode & 0o777).toString(8)}`);
fs.utimesSync(at("file"), 1000, 2000);
fs.cpSync(at("file"), at("stamped"), { preserveTimestamps: true });
lines.push(`times ${fs.statSync(at("stamped")).mtimeMs}`);
fs.cpSync(at("file"), at("deep/er/file"));
lines.push(fs.readFileSync(at("deep/er/file"), "utf8"));
globalThis.result = lines.join("\n").replaceAll(base, "~");
