// Timers that schedule timers, and promises inside them.
const log = [];
setTimeout(() => {
  log.push("a");
  setTimeout(() => log.push("a-inner"), 0);
  Promise.resolve().then(() => log.push("a-micro"));
}, 0);
setTimeout(() => {
  log.push("b");
  queueMicrotask(() => log.push("b-micro"));
}, 0);
setTimeout(() => console.log(JSON.stringify(log)), 30);
