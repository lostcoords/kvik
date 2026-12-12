// fs.ReadStream and fs.WriteStream: ranges, positions, fds, errors, close, and the legacy call without new.
import fs from "node:fs";
import { pipeline } from "node:stream/promises";

const log = (...a) => console.log(...a);
fs.writeFileSync("in.txt", "0123456789".repeat(10_000));
const events = [];
const r = fs.createReadStream("in.txt", { start: 5, end: 24, highWaterMark: 8 });
log("pending", r.pending, r.path, r.bytesRead);
r.on("open", (fd) => events.push(`open ${typeof fd}`));
r.on("ready", () => events.push("ready"));
const parts = [];
r.on("data", (c) => parts.push(c.toString()));
r.on("end", () => events.push("end"));
await new Promise((res) => r.on("close", res));
events.push("close");
log(events.join(","), JSON.stringify(parts), r.bytesRead, r.pending, r.destroyed);
const w = fs.createWriteStream("out.txt", { flags: "w" });
for (let i = 0; i < 1000; i++) w.write(`line ${i}\n`);
w.end();
await new Promise((res) => w.on("close", res));
log("written", w.bytesWritten, fs.readFileSync("out.txt", "utf8").split("\n").length);
await pipeline(fs.createReadStream("in.txt"), fs.createWriteStream("copy.txt"));
log("copy", fs.readFileSync("copy.txt", "utf8") === fs.readFileSync("in.txt", "utf8"));
const missing = fs.createReadStream("missing.txt");
missing.on("error", (e) => log("error", e.code, e.syscall, e.path, e.message));
await new Promise((res) => missing.on("close", res));
log("missing closed");
fs.writeFileSync("pos.txt", "aaaaaaaaaa");
const p = fs.createWriteStream("pos.txt", { flags: "r+", start: 3 });
p.end("XYZ");
await new Promise((res) => p.on("close", res));
log("pos", fs.readFileSync("pos.txt", "utf8"));
const fd = fs.openSync("in.txt", "r");
const byFd = fs.createReadStream(null, { fd, start: 0, end: 3, encoding: "utf8" });
let text = "";
for await (const c of byFd) text += c;
log("fd", text, byFd.closed);
const early = fs.createReadStream("in.txt");
early.destroy();
await new Promise((res) => early.on("close", res));
log("early", early.destroyed, early.fd);
const ws = fs.createWriteStream("closecb.txt");
ws.write("x");
ws.close(() => log("closed cb", fs.readFileSync("closecb.txt", "utf8")));
await new Promise((res) => ws.on("close", res));
try {
  fs.createReadStream("in.txt", { start: 5, end: 2 });
} catch (e) {
  log(e.code, e.message);
}
try {
  fs.createReadStream("in.txt", { start: -1 });
} catch (e) {
  log(e.code, e.message);
}
log(fs.ReadStream.name, fs.createReadStream("in.txt").destroy() instanceof fs.ReadStream);
const legacy = fs.ReadStream("in.txt", { end: 1 });
log("no new", legacy instanceof fs.ReadStream);
legacy.destroy();
