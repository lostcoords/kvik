// node:timers/promises and node:timers.
import timers from "node:timers";
import { setTimeout as sleep } from "node:timers/promises";

console.log(timers.setTimeout === setTimeout, typeof timers.clearTimeout);
const value = await sleep(5, "value");
console.log(value);
const controller = new AbortController();
const pending = sleep(1000, "x", { signal: controller.signal });
controller.abort();
try {
  await pending;
} catch (error) {
  console.log(error.name, error.code, error.message);
}
