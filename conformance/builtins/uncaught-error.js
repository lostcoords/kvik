// conformance: exit=1, ignore-stderr
// An uncaught exception ends the process with code 1; the stdout before it is kept.
console.log("before");
setTimeout(() => console.log("never"), 10);
throw new Error("uncaught");
