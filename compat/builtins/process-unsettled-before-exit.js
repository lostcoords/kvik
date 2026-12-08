// beforeExit runs before a waiting top-level await counts as unsettled, and it can settle it.
process.on("exit", (code) => console.log("exit", code));
await new Promise((resolve) => process.once("beforeExit", resolve));
console.log("settled by beforeExit");
