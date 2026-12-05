// node:crypto hashes and random values.
import { createHash, createHmac, randomBytes, randomUUID } from "node:crypto";

console.log(createHash("sha256").update("abc").digest("hex"));
console.log(createHash("md5").update("abc").digest("base64"), createHmac("sha1", "key").update("data").digest("hex"));
console.log(
  randomBytes(8).length,
  /^[0-9a-f-]{36}$/.test(randomUUID()),
  crypto.randomUUID().length,
  crypto.getRandomValues(new Uint8Array(4)).length,
);
