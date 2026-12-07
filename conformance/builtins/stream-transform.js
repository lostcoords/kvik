// node:stream: Transform, pipeline with generators, encodings, subclasses, and the operators.
import { Duplex, PassThrough, pipeline, Readable, Stream, Transform, Writable } from "node:stream";
import * as sp from "node:stream/promises";

const log = (...a) => console.log(...a);
const tick = () => new Promise((r) => setTimeout(r, 5));

// 5 transform with flush, objectMode
{
  const t = new Transform({
    objectMode: true,
    transform(c, e, cb) {
      cb(null, c * 2);
    },
    flush(cb) {
      this.push("F");
      cb();
    },
  });
  const out = [];
  t.on("data", (d) => out.push(d));
  t.on("end", () => log("5", JSON.stringify(out)));
  t.write(1);
  t.write(2);
  t.end(3);
  await tick();
}
// 7 pipeline callback, error propagation
{
  await new Promise((res) =>
    pipeline(
      Readable.from(["a", "b"]),
      new Transform({
        transform(c, e, cb) {
          cb(new Error("tx"));
        },
      }),
      new PassThrough(),
      (err) => {
        log("7", err?.message);
        res();
      },
    ),
  );
  await new Promise((res) =>
    pipeline(
      Readable.from(["a", "b"]),
      async function* (src) {
        for await (const c of src) yield c.toUpperCase();
      },
      new Writable({
        objectMode: true,
        write(c, e, cb) {
          log("7 w", c);
          cb();
        },
      }),
      (err, v) => {
        log("7 ok", err);
        res();
      },
    ),
  );
  const v = await sp.pipeline(Readable.from([1, 2, 3]), async (src) => {
    let s = 0;
    for await (const x of src) s += x;
    return s;
  });
  log("7 value", v);
}
// 10 encoding
{
  const r = new Readable({ read() {} });
  r.setEncoding("utf8");
  const b = Buffer.from("héllo");
  r.push(b.subarray(0, 2));
  r.push(b.subarray(2));
  r.push(null);
  const s = [];
  r.on("data", (d) => s.push(d));
  await new Promise((res) => r.on("end", res));
  log("10", JSON.stringify(s));
  const h = new Readable({ read() {}, encoding: "hex" });
  h.push("hi");
  h.push(null);
  log("10 hex", h.read());
}
// 11 instanceof + old style
{
  const d = new Duplex({
    read() {},
    write(c, e, cb) {
      cb();
    },
  });
  log(
    "11",
    d instanceof Writable,
    d instanceof Readable,
    d instanceof Stream,
    new PassThrough() instanceof Writable,
    {} instanceof Writable,
  );
  function Old(opts) {
    Readable.call(this, opts);
  }
  Object.setPrototypeOf(Old.prototype, Readable.prototype);
  const o = new Old({
    read() {
      this.push("old");
      this.push(null);
    },
  });
  o.on("data", (d) => log("11 old", String(d)));
  await tick();
  class Up extends Transform {
    _transform(c, e, cb) {
      cb(null, String(c).toUpperCase());
    }
  }
  const u = new Up();
  u.on("data", (d) => log("11 class", String(d)));
  u.end("q");
  await tick();
}
// 13 operators
log(
  "13",
  await Readable.from([1, 2, 3, 4])
    .filter((x) => x % 2)
    .map((x) => x * 10)
    .toArray(),
);
log(
  "13 reduce",
  await Readable.from([1, 2, 3]).reduce((a, b) => a + b, 0),
  await Readable.from([1, 2, 3, 4, 5]).drop(1).take(2).toArray(),
);
try {
  await Readable.from([]).reduce((a, b) => a + b);
} catch (e) {
  log("13 empty", e.code, e.message);
}
