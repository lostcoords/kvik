// process.nextTick runs before promise jobs, and both before timers.
setTimeout(() => console.log("timeout"), 0);
Promise.resolve().then(() => console.log("promise"));
queueMicrotask(() => console.log("microtask"));
process.nextTick(() => console.log("tick 1"));
process.nextTick(
  (a, b) => {
    console.log("tick 2", a, b);
    process.nextTick(() => console.log("tick nested"));
  },
  "x",
  "y",
);
(async () => {
  await null;
  console.log("await");
  process.nextTick(() => console.log("tick after await"));
})();
console.log("sync");
