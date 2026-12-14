// Read a folder through a Dir: sync and callback reads, recursion, encodings, closes, and errors.
import fs from "node:fs";
import fsp from "node:fs/promises";

fs.mkdirSync("d/a/b", { recursive: true });
for (let i = 0; i < 40; i++) fs.writeFileSync(`d/f${i}.txt`, "");
fs.writeFileSync("d/a/x.txt", "");
fs.writeFileSync("d/a/b/y.txt", "");

const dir = fs.opendirSync("d");
console.log(dir.path, dir instanceof fs.Dir);
const names = [];
for (let entry = dir.readSync(); entry !== null; entry = dir.readSync()) {
  names.push(`${entry.parentPath}/${entry.name}:${entry.isDirectory()}`);
}
console.log(names.length, JSON.stringify(names.sort().slice(0, 3)));
dir.closeSync();
for (const call of [() => dir.closeSync(), () => dir.readSync(), () => dir.read(() => {})]) {
  try {
    call();
  } catch (error) {
    console.log(error.code, error.message);
  }
}
await dir.read().catch((error) => console.log("read", error.code));
await dir.close().catch((error) => console.log("close", error.code));
await new Promise((resolve) => dir.close((error) => resolve(console.log("close callback", error.code))));

const below = [];
for await (const entry of await fsp.opendir("d", { recursive: true, bufferSize: 4 })) {
  below.push(`${entry.parentPath}/${entry.name}`);
}
console.log(below.length, JSON.stringify(below.filter((name) => !name.includes("/f")).sort()));

const bytes = await fsp.opendir("d", { encoding: "buffer" });
console.log(Buffer.isBuffer((await bytes.read()).name));
const reading = bytes.read();
console.log(bytes.readSync() !== null);
await reading;
await bytes.close();

const busy = fs.opendirSync("d", { bufferSize: 1 });
busy.readSync();
const pending = busy.read();
try {
  busy.readSync();
} catch (error) {
  console.log(error.code, error.message);
}
await pending;
await busy.close();

const order = [];
const all = fs.opendirSync("d");
for (let entry = all.readSync(); entry !== null; entry = all.readSync()) order.push(entry.name);
all.closeSync();
const queued = fs.opendirSync("d", { bufferSize: 2 });
const first = queued.read();
const second = queued.read();
const closing = queued.close();
await first;
console.log(order.indexOf((await second).name), await closing);

for (const bufferSize of [0, 1.5, "8", -1]) {
  try {
    fs.opendirSync("d", { bufferSize });
  } catch (error) {
    console.log(error.code, error.message);
  }
}
try {
  fs.opendirSync("missing", { bufferSize: 0 });
} catch (error) {
  console.log(error.code, error.syscall, error.path, error.message);
}
console.log(fs.Dir.prototype[Symbol.asyncIterator] === fs.Dir.prototype.entries);
await fsp.opendir("d/f1.txt").catch((error) => console.log(error.code, error.syscall, error.path, error.message));
{
  using disposed = fs.opendirSync("d");
  console.log(disposed.readSync() !== null);
}
await new Promise((resolve) =>
  fs.opendir("d", (error, opened) => {
    opened.read((readError, entry) => {
      console.log(readError, typeof entry.name);
      opened.close((closeError) => resolve(console.log("closed", closeError)));
    });
  }),
);
