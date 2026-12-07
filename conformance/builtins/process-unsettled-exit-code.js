// conformance: exit=3, ignore-stderr
// An unsettled top-level await keeps the exitCode that the program set; 13 is only for code 0.
process.exitCode = 3;
process.on("beforeExit", (code) => console.log("beforeExit", code));
process.on("exit", (code) => console.log("exit", code, process.exitCode));
await new Promise(() => {});
