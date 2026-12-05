// node:zlib round trips.
import zlib from "node:zlib";

const input = Buffer.from("hello hello hello hello");
console.log(
  zlib.gunzipSync(zlib.gzipSync(input)).toString(),
  zlib.inflateSync(zlib.deflateSync(input)).toString(),
  zlib.inflateRawSync(zlib.deflateRawSync(input)).length,
);
console.log(zlib.deflateSync(input).toString("hex"));
