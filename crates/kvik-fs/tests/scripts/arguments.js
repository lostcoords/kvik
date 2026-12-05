import fs from "node:fs";
import * as promises from "node:fs/promises";
const base = fs.realpathSync(FOLDER);
fs.mkdirSync(`${base}/dir/sub`, { recursive: true });
fs.writeFileSync(`${base}/file`, "hello");
const at = (name) => `${base}/${name}`;
const show = (error) => `${error.name} ${error.code} ${error.message}`;
const thrown = (run) => {
  try {
    run();
    return "returned";
  } catch (error) {
    return show(error);
  }
};
const fd = fs.openSync(at("file"), "r+");
const view = Buffer.alloc(4);
const lines = [
  thrown(() => fs.readFileSync(undefined)),
  thrown(() => fs.readFileSync(at("file"), 1)),
  thrown(() => fs.readFileSync(at("file"), "zz")),
  thrown(() => fs.readFileSync(at("file"), { encoding: "buffer" })),
  thrown(() => fs.readFileSync(-1)),
  thrown(() => fs.openSync("x", "zz")),
  thrown(() => fs.openSync("x", 1.5)),
  thrown(() => fs.openSync("x", "r", {})),
  thrown(() => fs.chmodSync(at("file"))),
  thrown(() => fs.chmodSync(at("file"), null)),
  thrown(() => fs.chmodSync(at("file"), -1)),
  thrown(() => fs.chmodSync(at("file"), "9")),
  thrown(() => fs.fchmodSync(fd)),
  thrown(() => fs.closeSync(-1)),
  thrown(() => fs.closeSync("1")),
  thrown(() => fs.truncateSync(at("file"), 1.5)),
  thrown(() => fs.truncateSync(at("file"), null)),
  thrown(() => fs.ftruncateSync(fd, "1")),
  thrown(() => fs.chownSync(at("file"), 2 ** 32, -1)),
  thrown(() => fs.chownSync(at("file"), "1", -1)),
  thrown(() => fs.utimesSync(at("file"), NaN, 1)),
  thrown(() => fs.utimesSync(at("file"), 1, Infinity)),
  thrown(() => fs.futimesSync(fd, "x", 1)),
  thrown(() => fs.rmSync(at("none"), { recursive: "x" })),
  thrown(() => fs.rmSync(at("none"), { force: 1 })),
  thrown(() => fs.rmSync(at("none"), 1)),
  thrown(() => fs.rmdirSync(at("dir"), { recursive: true })),
  thrown(() => fs.mkdirSync(at("m"), { recursive: 1 })),
  thrown(() => fs.mkdirSync(at("m"), { mode: "bad" })),
  thrown(() => fs.readdirSync(at("dir"), { recursive: 1 })),
  thrown(() => fs.readdirSync(at("dir"), "zz")),
  thrown(() => fs.readdirSync(at("dir"), 1)),
  thrown(() => fs.symlinkSync("a", at("l"), "zz")),
  thrown(() => fs.symlinkSync(1, at("l"))),
  thrown(() => fs.writeFileSync(at("file"), 12)),
  thrown(() => fs.writeFileSync(at("file"), "x", { flush: 1 })),
  thrown(() => fs.writeFileSync(at("file"), "x", "zz")),
  thrown(() => fs.readSync(fd, "x")),
  thrown(() => fs.readSync(fd, view, 0)),
  thrown(() => fs.readSync(fd, view, 0, 1, "x")),
  thrown(() => fs.readSync(fd, view, 0, 9, 0)),
  thrown(() => fs.readSync(fd, view, 0, -1, 0)),
  thrown(() => fs.readSync(fd, view, 0.5, 1, 0)),
  thrown(() => fs.readSync(fd, Buffer.alloc(0), 0, 1, 0)),
  String(fs.readSync(fd, view, 0, 2 ** 40, 0)),
  thrown(() => fs.writeSync(fd, 12)),
  thrown(() => fs.writeSync(fd, view, 5)),
  thrown(() => fs.writeSync(fd, view, 1, 9)),
  thrown(() => fs.writeSync(fd, view, 1, -1)),
  thrown(() => fs.writeSync(fd, "6", 0, "hex")),
  thrown(() => fs.readFile(undefined, () => {})),
  thrown(() => fs.readFile(at("file"))),
  thrown(() => fs.readFile(at("file"), "utf8")),
  thrown(() => fs.readFile(at("file"), { encoding: "zz" }, () => {})),
  thrown(() => fs.write(fd, 12, () => {})),
  thrown(() => fs.read(fd, "x", () => {})),
  thrown(() => fs.cp(at("file"), at("file2"), { force: 1 }, () => {})),
  thrown(() => fs.cpSync(at("file"), at("file2"), { dereference: true, verbatimSymlinks: true })),
  thrown(() => fs.cpSync(at("file"), at("file2"), { filter: 1 })),
  thrown(() => fs.cpSync(at("file"), at("file2"), { mode: 9 })),
  thrown(() => fs.cpSync(1, at("file2"))),
  String(fs.existsSync(undefined)),
];
fs.closeSync(fd);
const done = await new Promise((resolve) => fs.exists(undefined, resolve));
lines.push(`exists(undefined) ${done}`);
lines.push(thrown(() => fs.exists(at("file"))));
const rejected = async (run) => run().then(() => "fulfilled", show);
const pending = promises.readFile(undefined);
lines.push(pending instanceof Promise ? "promise" : "no promise");
lines.push(await pending.then(() => "fulfilled", show));
lines.push(await rejected(() => promises.readFile(0)));
lines.push(await rejected(() => promises.writeFile(1, "x")));
lines.push(await rejected(() => promises.appendFile(1, "x")));
lines.push(await rejected(() => promises.stat(at("file"), { bigint: false }).then((stats) => stats.size)));
lines.push(await rejected(() => promises.chmod(at("file"))));
lines.push(await rejected(() => promises.cp(at("file"), at("file2"), 1)));
globalThis.result = lines.join("\n").replaceAll(base, "~");
