// node:stream: the errors of write, push, and finished, and the destroy of a broken iteration.
import { finished, PassThrough, Readable, Writable } from "node:stream";

const log = (...a) => console.log(...a);
const tick = () => new Promise((r) => setTimeout(r, 5));

// 4 errors
{
  const w = new Writable({
    write(c, e, cb) {
      cb(new Error("boom"));
    },
  });
  w.on("error", (e) => log("4 error", e.message));
  w.on("close", () => log("4 close", w.destroyed, w.errored?.message));
  w.write("x", (e) => log("4 cb", e?.message));
  await tick();
  const w2 = new Writable({
    write(c, e, cb) {
      cb();
    },
  });
  w2.end();
  w2.write("x", (e) => log("4 after end", e.code));
  w2.on("error", (e) => log("4 err2", e.code, e.message));
  await tick();
  try {
    new Writable().write(5);
  } catch (e) {
    log("4 type", e.code, e.message);
  }
  try {
    new Writable().write(null);
  } catch (e) {
    log("4 null", e.code, e.message);
  }
  const r = new Readable();
  r.on("error", (e) => log("4 read", e.code, e.message));
  r.read();
  await tick();
}
// 8 finished
{
  const r = new Readable({ read() {} });
  finished(r, (err) => log("8 premature", err?.code));
  r.destroy();
  await tick();
  const p = new PassThrough();
  p.resume();
  finished(p, (err) => log("8 ok", err));
  p.end("x");
  await tick();
}
// 9 async iterator break destroys
{
  const r = Readable.from([1, 2, 3, 4]);
  for await (const x of r) {
    log("9", x);
    if (x === 2) break;
  }
  log("9 destroyed", r.destroyed);
}
