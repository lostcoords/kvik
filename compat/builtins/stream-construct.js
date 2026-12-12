// node:stream: the construct option holds reads, writes, and destroy until it calls back.
import { Duplex, Readable, Writable } from "node:stream";

const log = (...a) => console.log(...a);
const r = new Readable({
  construct(cb) {
    log("r construct");
    setTimeout(() => {
      this.data = ["a", "b"];
      cb();
    }, 5);
  },
  read() {
    this.push(this.data.shift() ?? null);
  },
});
r.on("data", (c) => log("data", String(c)));
await new Promise((res) => r.on("end", res));
const got = [];
const w = new Writable({
  construct(cb) {
    log("w construct");
    setTimeout(cb, 5);
  },
  write(c, e, cb) {
    got.push(String(c));
    cb();
  },
  final(cb) {
    log("final", got.join(","));
    cb();
  },
});
w.write("x");
w.write("y");
w.end("z");
await new Promise((res) => w.on("finish", res));
log("finish");
const failing = new Writable({
  construct(cb) {
    cb(new Error("no"));
  },
  write(c, e, cb) {
    cb();
  },
});
failing.on("error", (e) => log("error", e.message));
await new Promise((res) => failing.on("close", res));
log("closed", failing.destroyed);
const early = new Readable({
  construct(cb) {
    log("early construct");
    setTimeout(cb, 5);
  },
  read() {},
  destroy(err, cb) {
    log("early _destroy after construct");
    cb(err);
  },
});
early.destroy();
await new Promise((res) => early.on("close", res));
log("early closed");
const d = new Duplex({
  construct(cb) {
    log("d construct");
    cb();
  },
  read() {
    this.push(null);
  },
  write(c, e, cb) {
    log("d write", String(c));
    cb();
  },
});
d.end("q");
d.resume();
await new Promise((res) => d.on("finish", res));
let calls = 0;
const twice = new Readable({
  construct(cb) {
    calls++;
    cb();
    cb();
  },
  read() {},
});
twice.on("error", (e) => log("twice", e.code));
await new Promise((res) => twice.on("close", res));
log("construct calls", calls);
