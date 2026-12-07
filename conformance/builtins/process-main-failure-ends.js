// conformance: exit=1, ignore-stderr
// A failure of the main module ends the program before more JavaScript runs: no tick, immediate, or timer after exit.
process.on("exit", (code) => console.log("exit", code));
setImmediate(() => console.log("immediate"));
process.nextTick(() => console.log("tick"));
await null;
throw new Error("main failed");
