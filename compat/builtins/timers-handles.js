// The values that the timer functions return and accept.
const timer = setTimeout(() => console.log("never"), 5);
console.log(typeof timer, typeof timer.ref, typeof timer.unref, typeof timer.hasRef, typeof timer.refresh);
clearTimeout(timer);
clearTimeout(undefined);
clearTimeout(null);
clearTimeout(12_345);
clearInterval(undefined);
const again = setTimeout(() => console.log("number id ok"), 1);
console.log(typeof Number(again), Number.isFinite(Number(again)));
const interval = setInterval(() => {}, 1000);
clearInterval(interval);
const unref = setTimeout(() => console.log("unref never fires if loop is empty"), 2000);
unref.unref();
console.log(unref.hasRef());
setTimeout(() => console.log("done"), 20);
