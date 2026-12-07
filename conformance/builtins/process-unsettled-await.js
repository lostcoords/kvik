// conformance: exit=13, ignore-stderr
// A top-level await that never settles ends the process with code 13, and emits exit with it.
process.on("exit", (code) => console.log("exit", code));
console.log("waiting");
await new Promise(() => {});
