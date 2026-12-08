// process.stdin, process.stdout, and process.stderr are node:stream instances; pipe() does not end stdout/stderr.
import { stderr, stdin, stdout } from "node:process";
import { Readable, Stream, Writable } from "node:stream";

console.log(stdout === process.stdout, stderr === process.stderr, stdin === process.stdin);
console.log(
  stdout instanceof Writable,
  stdout instanceof Stream,
  stderr instanceof Writable,
  stderr instanceof Stream,
  stdin instanceof Readable,
  stdin instanceof Stream,
);
console.log(stdin.fd, stdout.fd, stderr.fd);
console.log(
  typeof Object.getOwnPropertyDescriptor(process, "stdin")?.get,
  typeof Object.getOwnPropertyDescriptor(process, "stdout")?.get,
  typeof Object.getOwnPropertyDescriptor(process, "stderr")?.get,
);

process.stdout.cork();
process.stdout.write("corked-1 ");
process.stdout.write("corked-2\n");
process.stdout.uncork();

process.stdout.write("68690a", "hex");

for (const call of [
  () => process.stdout.write(null),
  () => process.stdout.write(123),
  () => process.stdout.write("x", "no-such-encoding"),
]) {
  try {
    call();
    console.log("no throw");
  } catch (error) {
    console.log(error.name, error.code);
  }
}

await new Promise((resolve) => {
  const source = Readable.from(["piped-", "stdout\n"]);
  source.on("end", () => setTimeout(resolve, 10));
  source.pipe(process.stdout);
});
console.log("after stdout pipe:", process.stdout.writable, process.stdout.writableEnded);
process.stdout.write("still-stdout\n");

await new Promise((resolve) => {
  const source = Readable.from(["explicit-", "end\n"]);
  source.on("end", () => setTimeout(resolve, 10));
  source.pipe(process.stdout, { end: true });
});
console.log("after explicit end pipe:", process.stdout.writable, process.stdout.writableEnded);

await new Promise((resolve) => {
  const source = Readable.from(["piped-", "stderr\n"]);
  source.on("end", () => setTimeout(resolve, 10));
  source.pipe(process.stderr);
});
console.log("after stderr pipe:", process.stderr.writable, process.stderr.writableEnded);
process.stderr.write("still-stderr\n");

const chunks = [];
for await (const chunk of process.stdin) chunks.push(chunk);
console.log("stdin chunks:", chunks.length, "ended:", process.stdin.readableEnded);
