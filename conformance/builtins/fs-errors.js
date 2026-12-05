// The message, the code, and the fields of the errors of fs.
import fs from "node:fs";

/** Run `run` and print the error. */
function show(label, run) {
  try {
    run();
    console.log(label, "no error");
  } catch (error) {
    console.log(label, error.name, error.code, error.errno, error.syscall, JSON.stringify(error.path), error.message);
  }
}

fs.mkdirSync("dir");
fs.writeFileSync("file", "x");
fs.mkdirSync("full");
fs.writeFileSync("full/x", "x");
show("read missing", () => fs.readFileSync("missing"));
show("read dir", () => fs.readFileSync("dir"));
show("mkdir exists", () => fs.mkdirSync("dir"));
show("mkdir under file", () => fs.mkdirSync("file/sub"));
show("mkdir missing parent", () => fs.mkdirSync("no/parent"));
show("readdir file", () => fs.readdirSync("file"));
show("readdir missing", () => fs.readdirSync("missing"));
show("rmdir full", () => fs.rmdirSync("full"));
show("unlink dir", () => fs.unlinkSync("dir"));
show("unlink missing", () => fs.unlinkSync("missing"));
show("stat missing", () => fs.statSync("missing"));
show("rename missing", () => fs.renameSync("missing", "other"));
show("rm missing", () => fs.rmSync("missing"));
show("rm dir", () => fs.rmSync("dir"));
show("readlink file", () => fs.readlinkSync("file"));
show("copy missing", () => fs.copyFileSync("missing", "other"));
show("open missing", () => fs.openSync("missing", "r"));
show("access missing", () => fs.accessSync("missing"));
show("realpath missing", () => fs.realpathSync("missing"));
