// A rejection whose reason has no stack reaches uncaughtException as an UnhandledPromiseRejection; an error stays.
process.on("uncaughtException", (error, origin) => {
  console.log(error.constructor.name, error.name, error.code, origin);
  console.log(error.message);
});
Promise.reject(42);
setTimeout(() => Promise.reject({ ok: false }), 5);
setTimeout(() => Promise.reject(new TypeError("typed")), 10);
