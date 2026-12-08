// conformance: exit=13, ignore-stderr
// A top-level await that never settles ends with code 13, also in a program that never uses `process`.
console.log("waiting");
await new Promise(() => {});
