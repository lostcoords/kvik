// uncaughtExceptionMonitor runs before uncaughtException, and both get the origin: a throw of a timer, a rejection
// with no unhandledRejection listener, and a throw of the main module, which skips unhandledRejection.
process.on("uncaughtExceptionMonitor", (error, origin) => console.log("monitor", error.message, origin));
process.on("uncaughtException", (error, origin) => console.log("uncaught", error.message, origin));
setTimeout(() => {
  throw new Error("timer");
}, 0);
setTimeout(() => {
  Promise.reject(new Error("rejection"));
}, 5);
setTimeout(() => {
  process.on("unhandledRejection", (reason, promise) => console.log("unhandled", reason, promise instanceof Promise));
  Promise.reject(42);
}, 10);
setTimeout(() => console.log("still running"), 20);
throw new Error("main");
