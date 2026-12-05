// process.on("uncaughtException") and "unhandledRejection" handlers keep the process alive.
process.on("uncaughtException", (error, origin) => console.log("uncaught", error.message, origin));
process.on("unhandledRejection", (reason) => console.log("unhandled", reason.message));
setTimeout(() => {
  throw new Error("timer throw");
}, 0);
Promise.reject(new Error("rejected"));
setTimeout(() => console.log("still running"), 20);
