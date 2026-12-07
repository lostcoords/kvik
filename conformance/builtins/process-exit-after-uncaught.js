// conformance: exit=1, ignore-stderr
// An uncaught exception emits exit with code 1, before the process ends, over the exitCode that the program set.
process.exitCode = 5;
process.on("exit", (code) => console.log("exit", code, process.exitCode));
setTimeout(() => {
  throw new Error("boom");
}, 0);
setTimeout(() => console.log("never"), 20);
