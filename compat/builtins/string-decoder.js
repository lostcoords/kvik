// node:string_decoder: characters split across chunks, for each encoding, and the end of a stream.
import { StringDecoder } from "node:string_decoder";

const run = (encoding, chunks) => {
  const decoder = new StringDecoder(encoding);
  const out = chunks.map((chunk) => decoder.write(Buffer.from(chunk)));
  out.push(decoder.end());
  console.log(decoder.encoding, JSON.stringify(out));
};
run("utf8", [
  [0xe2, 0x82],
  [0xac, 0x41],
]);
run("utf8", [[0xe2, 0x82]]);
run("utf8", [[0xff, 0x41, 0xc3]]);
run("utf8", [[0xf0, 0x9f], [0x98], [0x80]]);
run("utf-8", [[0xef, 0xbb, 0xbf, 0x41]]);
run("utf16le", [[0x41], [0x00, 0x3d, 0xd8], [0x00, 0xde]]);
run("utf16le", [[0x41, 0x00, 0x3d]]);
run("ucs2", [[0x3d, 0xd8]]);
run("base64", [[0x61], [0x62, 0x63, 0x64]]);
run("base64url", [[0xfb, 0xff]]);
run("hex", [[0x61, 0xff]]);
run("latin1", [[0xe9]]);
run("ascii", [[0xe9, 0x41]]);
const decoder = new StringDecoder();
console.log(JSON.stringify([decoder.write("text"), decoder.end(Buffer.from([0x42]))]));
for (const bad of [() => new StringDecoder("bogus"), () => decoder.write(5)]) {
  try {
    bad();
  } catch (error) {
    console.log(error.name, error.code, error.message);
  }
}
