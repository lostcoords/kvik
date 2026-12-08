// A rejection handled in the same turn is not reported.
const rejected = Promise.reject(new Error("late"));
await null;
rejected.catch((error) => console.log("caught", error.message));
await new Promise((resolve) => setTimeout(resolve, 10));
console.log("end");
