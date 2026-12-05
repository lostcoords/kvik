// conformance: exit=1, ignore-stderr
// A rejection that nobody handles ends the process with code 1.
console.log("start");
Promise.reject(new Error("unhandled"));
setTimeout(() => console.log("never"), 30);
