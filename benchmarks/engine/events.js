/** node:events: emit to one and to three listeners, and add and remove a listener. */

import { EventEmitter } from "node:events";

const emitter = new EventEmitter();
let count = 0;
emitter.on("one", (value) => {
  count += value;
});
for (let index = 0; index < 3; index++) {
  emitter.on("three", (value) => {
    count += value;
  });
}

let start = performance.now();
for (let i = 0; i < 1_000_000; i++) emitter.emit("one", 1);
console.log(`events/emit-one x1M ${(performance.now() - start).toFixed(1)}`);

start = performance.now();
for (let i = 0; i < 300_000; i++) emitter.emit("three", 1);
console.log(`events/emit-three x300k ${(performance.now() - start).toFixed(1)}`);

const listener = () => {};
start = performance.now();
for (let i = 0; i < 300_000; i++) emitter.on("churn", listener).off("churn", listener);
console.log(`events/on-off x300k ${(performance.now() - start).toFixed(1)}`);

if (count !== 1_900_000) throw new Error(`counted ${count}`);
