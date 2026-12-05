// The order of sync code, microtasks, and timers.
const log = (text) => console.log(text);
setTimeout(() => log("timeout"), 0);
Promise.resolve()
  .then(() => log("promise 1"))
  .then(() => log("promise 2"));
queueMicrotask(() => log("microtask"));
(async () => {
  log("async start");
  await null;
  log("async after await");
  await new Promise((resolve) => setTimeout(resolve, 0));
  log("async after timeout");
})();
new Promise((resolve) => {
  log("executor");
  resolve();
}).then(() => log("promise 3"));
log("sync end");
