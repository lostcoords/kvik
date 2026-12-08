// Concatenate, slice, compare, search, and fill buffers.
import { Buffer } from "node:buffer";

const a = Buffer.from("hello");
const b = Buffer.from(" world");
const joined = Buffer.concat([a, b]);
console.log(joined.toString(), Buffer.concat([a, b], 7).toString(), Buffer.concat([]).length);
const slice = joined.subarray(1, 4);
slice[0] = 0x45;
console.log(joined.toString(), joined.slice(-5).toString());
console.log(Buffer.compare(a, b), a.compare(Buffer.from("hello")), a.equals(Buffer.from("hello")));
console.log(joined.indexOf("o"), joined.lastIndexOf("o"), joined.includes("wor"), joined.indexOf(Buffer.from("zz")));
console.log(Buffer.alloc(4, "ab"), Buffer.alloc(3, 1), Buffer.allocUnsafe(2).length, Buffer.alloc(0));
console.log(Buffer.isBuffer(a), Buffer.isBuffer(new Uint8Array(1)), a instanceof Uint8Array);
const copy = Buffer.alloc(8);
console.log(a.copy(copy, 2), copy);
console.log(Buffer.from([1, 2, 3]).reverse(), Buffer.from("abc").fill("z", 1));
console.log(JSON.stringify(Buffer.from("hi")), Buffer.from(JSON.parse(JSON.stringify(Buffer.from("hi")))).toString());
console.log(JSON.stringify([...Buffer.from("ab").entries()]), JSON.stringify(Buffer.from("ab").toJSON()));
console.log(Buffer.from(new Uint16Array([1, 2]).buffer));
console.log(Buffer.from("abc").swap16 ? "swap16" : "none");
