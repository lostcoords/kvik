// conformance: exit=7, ignore-stderr
// A listener of uncaughtException that throws ends the process with code 7, and exit is not emitted.
process.on("exit", (code) => console.log("exit", code));
process.on("uncaughtException", () => {
  console.log("handler");
  throw new Error("again");
});
setTimeout(() => {
  throw new Error("boom");
}, 0);
setTimeout(() => console.log("never"), 20);
