// node:stream: Readable, Transform, pipeline.
import { PassThrough, Readable, Transform, Writable } from "node:stream";
import { pipeline } from "node:stream/promises";

const chunks = [];
const upper = new Transform({
  transform(chunk, encoding, callback) {
    callback(null, chunk.toString().toUpperCase());
  },
});
const sink = new Writable({
  write(chunk, encoding, callback) {
    chunks.push(chunk.toString());
    callback();
  },
});
await pipeline(Readable.from(["a", "b", "c"]), upper, sink);
console.log(JSON.stringify(chunks));
const pass = new PassThrough();
pass.end("pass through");
for await (const chunk of pass) console.log(chunk.toString());
console.log(
  await Readable.from([1, 2, 3])
    .map((n) => n * 2)
    .toArray(),
);
