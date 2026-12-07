// An uncaught exception that a listener handles turns the loop once more, so beforeExit comes again.
let throws = 0;
process.on("uncaughtException", (error) => console.log("uncaught", error.message));
process.on("beforeExit", (code) => {
  console.log("beforeExit", code);
  if (throws < 2) {
    throws += 1;
    throw new Error(`from beforeExit ${throws}`);
  }
});
process.on("exit", (code) => console.log("exit", code));
