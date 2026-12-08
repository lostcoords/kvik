// A throw of a listener of unhandledRejection, of a signal, of beforeExit, or of exit is an uncaught exception.
process.on("uncaughtException", (error, origin) => console.log("uncaught", error.message, origin));
process.on("unhandledRejection", () => {
  throw new Error("from unhandledRejection");
});
Promise.reject(new Error("rejected"));
process.on("SIGUSR2", () => {
  throw new Error("from signal");
});
setTimeout(() => process.kill(process.pid, "SIGUSR2"), 5);
setTimeout(() => {}, 30);
let first = true;
process.on("beforeExit", () => {
  if (!first) return;
  first = false;
  throw new Error("from beforeExit");
});
process.on("exit", (code) => {
  console.log("exit", code);
  throw new Error("from exit");
});
