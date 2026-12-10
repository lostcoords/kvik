import fs from "node:fs";
import * as promises from "node:fs/promises";
import os from "node:os";
const base = fs.realpathSync(FOLDER);
fs.mkdirSync(`${base}/full`, { recursive: true });
fs.writeFileSync(`${base}/full/a`, "");
fs.writeFileSync(`${base}/exists`, "");
const at = (name) => `${base}/${name}`;
const show = (error) =>
  `${error.constructor.name} ${error.message.replaceAll(base, "~")} | ${Object.keys(error).filter((key) => key !== "stack").join(",")} ${error.errno === -os.constants.errno[error.code] ? "-errno(code)" : error.errno}`;
const sync = [
  () => fs.readFileSync(at("none")),
  () => fs.readFileSync(at("full")),
  () => fs.writeFileSync(at("no/x"), ""),
  () => fs.openSync(at("exists"), "wx"),
  () => fs.readdirSync(at("exists")),
  () => fs.readdirSync(at("exists"), { recursive: true }),
  () => fs.statSync(at("none")),
  () => fs.statSync(at("exists/x")),
  () => fs.lstatSync(at("none")),
  () => fs.lstatSync(at("exists/x"), { throwIfNoEntry: false }),
  () => fs.mkdirSync(at("full")),
  () => fs.rmSync(at("none")),
  () => fs.rmSync(at("exists/x"), { force: true }),
  () => fs.rmdirSync(at("full")),
  () => fs.renameSync(at("none"), at("other")),
  () => fs.copyFileSync(at("exists"), at("exists"), fs.constants.COPYFILE_EXCL),
  () => fs.closeSync(999),
  () => fs.readSync(999, Buffer.alloc(1)),
  () => fs.realpathSync(at("none/x/y")),
  () => fs.realpathSync(at("none/../exists")),
  () => fs.realpathSync.native(at("none")),
  () => fs.truncateSync(at("full"), 0),
  () => fs.linkSync(at("none"), at("other")),
  () => fs.symlinkSync("a", at("exists")),
  () => fs.readlinkSync(at("exists")),
  () => fs.chownSync(at("none"), -1, -1),
  () => fs.utimesSync(at("none"), 1, 1),
  () => fs.mkdtempSync(at("no/x-")),
  () => fs.accessSync(at("none")),
  () => fs.accessSync(at("exists"), fs.constants.X_OK),
];
const lines = [];
for (const run of sync) {
  try {
    const value = run();
    lines.push(`returned ${value}`);
  } catch (error) {
    lines.push(show(error));
  }
}
const rejected = async (run) => run().then(() => "fulfilled", show);
lines.push(await rejected(() => promises.readFile(at("none"))));
lines.push(await rejected(() => promises.readFile(at("full"))));
lines.push(await rejected(() => promises.realpath(at("none"))));
lines.push(await rejected(() => promises.rm(at("full"))));
lines.push(await rejected(() => promises.rm(at("none"))));
lines.push(await rejected(() => promises.mkdtemp(at("no/x-"))).then((line) => line.replace(/x-\w+'/, "x-?'")));
const callback = (run) => new Promise((resolve) => run((error) => resolve(show(error))));
lines.push(await callback((done) => fs.readFile(at("full"), done)));
lines.push(await callback((done) => fs.realpath(at("none"), done)));
lines.push(await callback((done) => fs.realpath.native(at("none"), done)));
lines.push(String(fs.statSync(at("none"), { throwIfNoEntry: false })));
const sweep = [];
for (const name of ["stat", "readFile", "realpath"]) sweep.push(`${name}:${fs[name].name}`);
sweep.push(`stat:${promises.stat.name}`);
lines.push(sweep.join(" "));
globalThis.result = lines.join("\n").replaceAll(base, "~");
