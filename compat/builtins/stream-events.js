// node:stream: the order of the events of Readable, Writable, Duplex, and pipe, with backpressure.
import { Duplex, Readable, Writable } from "node:stream";

const log = (...a) => console.log(...a);
const tick = () => new Promise((r) => setTimeout(r, 5));

// 1 event order of a readable with data listener
{
  const r = new Readable({ read() {} });
  for (const e of ["data", "end", "close", "pause", "resume"])
    r.on(e, (x) => log("1", e, x === undefined ? "" : String(x)));
  r.push("a");
  r.push("b");
  r.push(null);
  await tick();
}
// 2 paused mode with readable
{
  const r = new Readable({ read() {} });
  r.push("x");
  r.push("yz");
  r.on("readable", () => {
    for (let c = r.read(1); c !== null; c = r.read(1)) log("2 read", String(c));
  });
  r.on("end", () => log("2 end"));
  await tick();
  r.push(null);
  await tick();
}
// 3 writable backpressure / drain / finish order
{
  const w = new Writable({
    highWaterMark: 3,
    write(c, e, cb) {
      log("3 write", String(c), e);
      setTimeout(cb, 1);
    },
    final(cb) {
      log("3 final");
      cb();
    },
  });
  for (const e of ["drain", "finish", "close", "prefinish"]) w.on(e, () => log("3", e));
  log("3 ret", w.write("ab"), w.write("cd"), w.writableLength, w.writableNeedDrain);
  w.end("e", () => log("3 end cb"));
  await tick();
  await tick();
}
// 6 pipe with backpressure
{
  let n = 0;
  const r = new Readable({
    highWaterMark: 4,
    read() {
      n++ < 5 ? this.push(`chunk${n}`) : this.push(null);
    },
  });
  const got = [];
  const w = new Writable({
    highWaterMark: 2,
    write(c, e, cb) {
      got.push(String(c));
      setTimeout(cb, 1);
    },
  });
  w.on("finish", () => log("6 finish", got.join(",")));
  w.on("pipe", () => log("6 pipe"));
  w.on("unpipe", () => log("6 unpipe"));
  r.pipe(w);
  await new Promise((res) => w.on("close", res));
  log("6 close");
}
// 12 halfOpen + duplex end
{
  const d = new Duplex({
    allowHalfOpen: false,
    read() {},
    write(c, e, cb) {
      cb();
    },
  });
  d.on("finish", () => log("12 finish"));
  d.on("end", () => log("12 end"));
  d.on("close", () => log("12 close"));
  d.resume();
  d.push(null);
  await tick();
}
// 14 readable read(n) partial buffer
{
  const r = new Readable({ read() {} });
  r.push("hello");
  r.push(" world");
  log("14", String(r.read(3)), String(r.read(4)), r.readableLength, String(r.read()), r.read());
}
// 15 cork / writev
{
  const w = new Writable({
    writev(chunks, cb) {
      log("15 writev", chunks.map((c) => String(c.chunk)).join("|"));
      cb();
    },
    write(c, e, cb) {
      log("15 write", String(c));
      cb();
    },
  });
  w.write("a");
  w.cork();
  w.write("b");
  w.write("c");
  process.nextTick(() => w.uncork());
  await tick();
}
