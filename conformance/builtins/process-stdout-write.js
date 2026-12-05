// process.stdout.write and process.stderr.write: no newline added, return values, callbacks.
console.log(process.stdout.write("no newline"));
process.stdout.write("\n");
process.stdout.write("a");
process.stdout.write("b\n");
process.stdout.write(Buffer.from("buffer\n"));
process.stdout.write(new Uint8Array([104, 105, 10]));
process.stderr.write("to stderr\n");
process.stdout.write("with callback\n", () => console.log("callback called"));
process.stdout.write("é✓😀\n");
console.log(process.stdout.columns, process.stdout.writable);
