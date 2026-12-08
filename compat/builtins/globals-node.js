// The globals that only Node defines: the names that are missing.
const names = ["process", "setImmediate", "clearImmediate"];
console.log(JSON.stringify(names.filter((name) => typeof globalThis[name] === "undefined")));
console.log(typeof require, typeof module, typeof exports, typeof __dirname, typeof __filename);
