// setImmediate runs after the promise jobs, and before a timer that an I/O callback sets.
import fs from "node:fs";

const log = [];
const io = [];
setImmediate(() => log.push("immediate 1"));
setImmediate((a) => log.push(`immediate 2 ${a}`), "arg");
const cancelled = setImmediate(() => log.push("cancelled"));
clearImmediate(cancelled);
Promise.resolve().then(() => log.push("promise"));
fs.readFile(import.meta.filename, () => {
  setTimeout(() => io.push("timeout in io"), 0);
  setImmediate(() => io.push("immediate in io"));
});
setTimeout(() => console.log(JSON.stringify(log), JSON.stringify(io)), 50);
