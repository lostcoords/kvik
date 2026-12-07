// process.on of a signal: listeners get the name and the number, a signal the system cannot catch throws, and a
// listener of a signal does not keep the process alive.
try {
  process.on("SIGKILL", () => {});
} catch (error) {
  console.log(error.name, error.message, error.code, error.errno, error.syscall);
}
console.log("SIGKILL listeners", process.listenerCount("SIGKILL"));

let heard = 0;
process.once("SIGUSR2", (name) => console.log("once", name));
process.on("SIGUSR2", (name, number) => {
  heard += 1;
  console.log("on", name, typeof number);
  if (heard < 2) {
    process.kill(process.pid, "SIGUSR2");
    return;
  }
  process.removeAllListeners("SIGUSR2");
  console.log("SIGUSR2 listeners", process.listenerCount("SIGUSR2"));
});
process.kill(process.pid, "SIGUSR2");

const interval = setInterval(() => {}, 1000);
process.on("SIGTERM", (name) => {
  console.log("stop at", name);
  clearInterval(interval);
});
setTimeout(() => process.kill(process.pid, "SIGTERM"), 10);

process.on("SIGINT", () => console.log("never"));

const keep = setTimeout(() => console.log("never"), 2000);
setTimeout(() => {
  process.once("SIGUSR1", (name) => {
    console.log("lone once", name, process.listenerCount("SIGUSR1"));
    clearTimeout(keep);
  });
  process.kill(process.pid, "SIGUSR1");
}, 30);

const again = () => console.log("heard again");
setTimeout(() => {
  process.once("SIGHUP", () => console.log("never: removed"));
  process.removeAllListeners("SIGHUP");
  process.on("SIGHUP", again);
  process.kill(process.pid, "SIGHUP");
  setTimeout(() => process.off("SIGHUP", again), 20);
}, 60);
