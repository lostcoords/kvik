// conformance: exit=3
// process.exitCode ends the process after the loop drains.
process.exitCode = 3;
setTimeout(() => console.log("timer ran before exit"), 5);
process.on("exit", (code) => console.log("exit event", code));
