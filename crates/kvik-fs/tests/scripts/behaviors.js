import fs from "node:fs";
import * as promises from "node:fs/promises";
const base = fs.realpathSync(FOLDER);
const at = (name) => `${base}/${name}`;
const lines = [];
fs.mkdirSync(at("tree/b/c"), { recursive: true });
fs.mkdirSync(at("tree/a"), { recursive: true });
fs.writeFileSync(at("tree/z"), "z");
fs.writeFileSync(at("tree/a/y"), "y");
fs.writeFileSync(at("tree/b/c/x"), "x");
fs.writeFileSync(at("f"), "hello");

lines.push(`constants ${Object.keys(fs).filter((name) => /^[A-Z_]+$/.test(name)).join(",")} ${fs.constants.F_OK} ${fs.constants.UV_DIRENT_DIR}`);
lines.push(`names ${fs.stat.name} ${fs.readFile.name} ${promises.stat.name} ${promises.readdir.name} ${fs.promises === promises.default}`);
lines.push(`recursive ${fs.readdirSync(at("tree"), { recursive: true }).join(" ")}`);
lines.push(`dirents ${fs.readdirSync(at("tree"), { recursive: true, withFileTypes: true }).map((entry) => `${entry.name}:${entry.parentPath}:${entry.isDirectory() ? "d" : "f"}`).join(" ")}`);
lines.push(`slash ${fs.readdirSync(`${at("tree")}/`, { recursive: true }).join(" ")}`);
lines.push(`async ${(await promises.readdir(at("tree"), { recursive: true })).join(" ")}`);
lines.push(`hex ${fs.readdirSync(at("tree/a"), { encoding: "hex" })} ${fs.readdirSync(at("tree/b"), "hex")}`);
const names = fs.readdirSync(at("tree"), { encoding: "buffer" });
lines.push(`buffer ${names.map((name) => `${Buffer.isBuffer(name)}:${name}`).join(" ")}`);
const entry = fs.readdirSync(at("tree"), { encoding: "buffer", withFileTypes: true })[0];
lines.push(`dirent buffer ${Buffer.isBuffer(entry.name)} ${typeof entry.parentPath}`);
fs.symlinkSync("f", at("link"));
lines.push(`readlink ${fs.readlinkSync(at("link"), "hex")} ${Buffer.isBuffer(fs.readlinkSync(at("link"), "buffer"))}`);
lines.push(`realpath ${Buffer.isBuffer(fs.realpathSync(at("link"), "buffer"))} ${fs.realpathSync(at("link")) === fs.realpathSync.native(at("link"))} ${fs.realpathSync.native.name === fs.realpathSync.native.name}`);
lines.push(`mkdtemp ${Buffer.isBuffer(fs.mkdtempSync(at("t-"), "buffer"))} ${fs.mkdtempSync(at("t-"), "hex").length > at("t-").length}`);

const stats = fs.statSync(at("f"));
const date = stats.atime;
lines.push(`stats ${date instanceof Date} ${stats.atime === date} ${Object.keys(stats).includes("atime")}`);
stats.mtime = new Date(0);
lines.push(`assigned ${stats.mtime.getTime()} ${Object.keys(stats).includes("mtime")} ${stats.isFile()} ${stats instanceof fs.Stats}`);
lines.push(`missing ${fs.statSync(at("f/x"), { throwIfNoEntry: false })}`);
try {
  fs.lstatSync(at("f/x"), { throwIfNoEntry: false });
} catch (error) {
  lines.push(`lstat ${error.code}`);
}
lines.push(`lstat none ${fs.lstatSync(at("none"), { throwIfNoEntry: false })}`);

fs.truncateSync(at("f"), -5);
lines.push(`truncate negative ${fs.statSync(at("f")).size}`);
fs.writeFileSync(at("f"), "hello");
const fd = fs.openSync(at("f"), "r+");
fs.ftruncateSync(fd, -1);
lines.push(`ftruncate negative ${fs.fstatSync(fd).size}`);
fs.chownSync(at("f"), -1, -1);
fs.lchownSync(at("f"), -1, -1);
lines.push("chown unchanged");
fs.writeFileSync(at("f"), "hello");
fs.utimesSync(at("f"), -5, "7");
lines.push(`utimes ${fs.statSync(at("f")).mtimeMs} ${Math.abs(fs.statSync(at("f")).atimeMs - Date.now()) < 60_000}`);
fs.copyFileSync(at("f"), at("f"));
lines.push(`copy onto itself ${fs.readFileSync(at("f"), "utf8")}`);
fs.linkSync(at("f"), at("hard"));
fs.copyFileSync(at("f"), at("hard"));
lines.push(`copy onto a link ${fs.readFileSync(at("hard"), "utf8")}`);

const view = Buffer.alloc(3);
lines.push(
  `readSync ${[
    fs.readSync(fd, view),
    fs.readSync(fd, view, null),
    fs.readSync(fd, view, { position: 1, length: 2 }),
    fs.readSync(fd, view, 0, 3, 0),
    fs.readSync(fd, view, 0, 3, null),
    fs.readSync(fd, view, 1, 1, 0n),
    fs.readSync(fd, view, 0, 0, 0),
  ].join(" ")}`,
);
const written = fs.openSync(at("w"), "w+");
lines.push(
  `writeSync ${[
    fs.writeSync(written, "abc"),
    fs.writeSync(written, "d", 0),
    fs.writeSync(written, "e", null, "utf8"),
    fs.writeSync(written, Buffer.from("XYZ")),
    fs.writeSync(written, Buffer.from("XYZ"), 1),
    fs.writeSync(written, Buffer.from("XYZ"), 1, 1),
    fs.writeSync(written, Buffer.from("XYZ"), 0, 1, 0),
    fs.writeSync(written, Buffer.from("XYZ"), { offset: 1, length: 1, position: 5 }),
    fs.writeSync(written, "6869", 0, "hex"),
  ].join(" ")} ${JSON.stringify(fs.readFileSync(at("w"), "latin1"))}`,
);
const forms = [];
const done = (resolve) => (...results) => {
  forms.push(results.map((result) => (Buffer.isBuffer(result) ? `${result.length}:${result.toString().replaceAll("\0", ".")}` : String(result))).join("/").replace(/\.{20,}/, "..."));
  resolve();
};
await new Promise((resolve) => fs.read(fd, done(resolve)));
await new Promise((resolve) => fs.read(fd, Buffer.alloc(3), done(resolve)));
await new Promise((resolve) => fs.read(fd, { buffer: Buffer.alloc(3), position: 0 }, done(resolve)));
await new Promise((resolve) => fs.read(fd, Buffer.alloc(3), { position: 1 }, done(resolve)));
await new Promise((resolve) => fs.read(fd, Buffer.alloc(3), 0, 3, 0, done(resolve)));
await new Promise((resolve) => fs.write(written, "hi", done(resolve)));
await new Promise((resolve) => fs.write(written, "yo", 0, done(resolve)));
await new Promise((resolve) => fs.write(written, Buffer.from("ab"), 1, done(resolve)));
await new Promise((resolve) => fs.write(written, Buffer.from("ab"), { offset: 1 }, done(resolve)));
lines.push(`callbacks ${forms.join(" ")}`);
fs.closeSync(fd);
fs.closeSync(written);

const handle = await promises.open(at("f"), "r+");
lines.push(`handle ${typeof handle.fd} ${await promises.readFile(handle, "utf8")}`);
await promises.writeFile(handle, "HE", { encoding: "utf8" });
lines.push(`wrote ${fs.readFileSync(at("f"), "utf8")}`);
const read = await handle.read();
lines.push(`read ${read.bytesRead} ${read.buffer.length}`);
const part = await handle.read({ buffer: Buffer.alloc(2), position: 0 });
lines.push(`read options ${part.bytesRead} ${part.buffer}`);
const second = await handle.read(Buffer.alloc(3), { position: 1 });
lines.push(`read buffer options ${second.bytesRead} ${second.buffer}`);
await handle.close();
lines.push(`closed ${handle.fd}`);
for (const [name, run] of [
  ["read", () => handle.read(Buffer.alloc(1), 0, 1, 0)],
  ["write", () => handle.write("x")],
  ["stat", () => handle.stat()],
  ["readFile", () => handle.readFile()],
  ["writeFile", () => handle.writeFile("x")],
  ["truncate", () => handle.truncate(1)],
  ["sync", () => handle.sync()],
]) {
  await run().then(
    () => lines.push(`${name} fulfilled`),
    (error) => lines.push(`${name} ${error.code} ${error.syscall} ${error.message} ${Object.keys(error).join(",")}`),
  );
}
lines.push(`close again ${await handle.close()}`);
for (const run of [() => promises.readFile(0), () => promises.writeFile(1, "x"), () => promises.appendFile(1, "x")]) {
  await run().then(
    () => lines.push("number fulfilled"),
    (error) => lines.push(`number ${error.code} ${error.message}`),
  );
}
globalThis.result = lines.join("\n").replaceAll(base, "~");
