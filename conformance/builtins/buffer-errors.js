// The errors of the Buffer constructors.
import { Buffer } from "node:buffer";

for (const run of [
  () => Buffer.from(5),
  () => Buffer.from({}),
  () => Buffer.from(null),
  () => Buffer.alloc("5"),
  () => Buffer.from("a", "nope"),
  () => Buffer.concat("x"),
  () => Buffer.concat([1]),
]) {
  try {
    run();
    console.log("no error");
  } catch (error) {
    console.log(error.name, error.code, error.message);
  }
}
