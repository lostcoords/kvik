// Thenables, await of non-promises, and the ticks of async functions.
const log = [];
const thenable = {
  then(resolve) {
    log.push("then called");
    resolve("thenable");
  },
};
const done = (async () => {
  log.push(await thenable);
  log.push(await 1);
  const inner = async () => "inner";
  log.push(await inner());
  return "ret";
})();
Promise.resolve()
  .then(() => log.push("p1"))
  .then(() => log.push("p2"))
  .then(() => log.push("p3"))
  .then(() => log.push("p4"));
log.push("sync");
log.push(await done);
console.log(JSON.stringify(log));
