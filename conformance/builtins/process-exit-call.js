// conformance: exit=4
// process.exit stops at once: pending timers and later lines do not run.
setTimeout(() => console.log("never"), 0);
process.on("exit", (code) => console.log("exit event", code));
console.log("before");
process.exit(4);
console.log("after");
