// Create buffers from each encoding and convert back.
import { Buffer } from "node:buffer";

const text = "héllo wörld ✓ 😀";
const buffer = Buffer.from(text);
console.log(buffer, buffer.length, buffer.byteLength);
for (const encoding of ["utf8", "hex", "base64", "base64url", "latin1", "binary", "ascii", "utf16le", "ucs2"]) {
  const encoded = buffer.toString(encoding);
  console.log(encoding, JSON.stringify(encoded), Buffer.from(encoded, encoding).length);
}
console.log(Buffer.byteLength("😀"), Buffer.byteLength("abc", "hex"), Buffer.byteLength("YWJj", "base64"));
console.log(Buffer.from("zz", "hex"), Buffer.from("abc", "hex"), Buffer.from("a b", "base64"));
console.log(Buffer.isEncoding("utf8"), Buffer.isEncoding("UTF-8"), Buffer.isEncoding("nope"));
console.log(globalThis.Buffer === Buffer);
