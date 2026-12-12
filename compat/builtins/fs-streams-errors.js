// fs streams: autoClose false keeps a failed stream open, flags and mode fail at open, and the fields keep the given values.
import fs from "node:fs";

const log = (...a) => console.log(...a);
fs.mkdirSync("dir", { recursive: true });
const d = fs.createReadStream("dir", { autoClose: false });
const ev = [];
d.on("open", () => ev.push("open"));
d.on("ready", () => ev.push("ready"));
d.on("close", () => ev.push("close"));
d.resume();
await new Promise((res) =>
  d.on("error", (e) => {
    ev.push(`error:${e.code}`);
    res();
  }),
);
await new Promise((res) => setTimeout(res, 20));
log(ev.join(","), d.destroyed, typeof d.fd);
const f = fs.createReadStream("dir/x", { flags: "zz" });
f.on("error", (e) => log("flags error", e.code));
await new Promise((res) => f.on("close", res));
const m = fs.createWriteStream("m.txt", { mode: "9" });
m.on("error", (e) => log("mode error", e.code));
await new Promise((res) => m.on("close", res));
fs.writeFileSync("w.txt", "abcdef");
const w = fs.createWriteStream("w.txt");
log("fields", w.flags, w.mode, w.start, fs.createReadStream("w.txt", { start: 1, end: 4 }).start);
w.end();
try {
  fs.createWriteStream("x.txt", { flush: "x" });
} catch (e) {
  log(e.code, e.message);
}
const r = fs.createReadStream("w.txt");
log("type", typeof r.pipe, typeof r.on);
r.destroy();
