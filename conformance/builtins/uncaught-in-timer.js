// conformance: exit=1, ignore-stderr
// An exception of a timer callback ends the process with code 1.
console.log("start");
setTimeout(() => {
  throw new Error("from timer");
}, 0);
setTimeout(() => console.log("never"), 30);
