// The order of timers by delay and by creation, with gaps that a loaded machine does not reorder.
const log = [];
setTimeout(() => log.push("t75"), 75);
setTimeout(() => log.push("t0-a"), 0);
setTimeout(() => log.push("t0-b"));
setTimeout(() => log.push("t1"), 1);
setTimeout(() => log.push("t25"), 25);
const cancelled = setTimeout(() => log.push("cancelled"), 10);
clearTimeout(cancelled);
setTimeout((a, b) => log.push(`args ${a} ${b}`), 50, "x", "y");
let ticks = 0;
const interval = setInterval(() => {
  ticks += 1;
  log.push(`interval ${ticks}`);
  if (ticks === 3) clearInterval(interval);
}, 100);
setTimeout(() => console.log(JSON.stringify(log)), 450);
