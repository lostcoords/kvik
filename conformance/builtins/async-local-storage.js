// AsyncLocalStorage follows its run, AsyncResource.bind, and the callbacks of timers, immediates, and microtasks.
import { AsyncLocalStorage, AsyncResource } from "node:async_hooks";

const seen = [];
const storage = new AsyncLocalStorage({ name: "s", defaultValue: "default" });
const other = new AsyncLocalStorage();
seen.push([storage.name, other.name, storage.getStore(), other.getStore() ?? null]);
seen.push(storage.run(1, (a, b) => [storage.getStore(), a, b], "a", "b"));
storage.run(1, () =>
  other.run(2, () => seen.push([storage.getStore(), other.getStore(), storage.exit(() => storage.getStore()) ?? null])),
);
const later = storage.run(3, () => AsyncResource.bind(() => storage.getStore()));
const snapshot = storage.run(4, () => AsyncLocalStorage.snapshot());
seen.push([later(), snapshot(() => storage.getStore()), storage.getStore()]);
storage.run(5, () => {
  storage.enterWith(6);
  seen.push(["enterWith", storage.getStore()]);
});
seen.push(["after", storage.getStore()]);
try {
  storage.run(7, () => {
    throw new Error("boom");
  });
} catch {
  seen.push(["threw", storage.getStore()]);
}
await new Promise((resolve) => {
  storage.run(8, () => {
    setTimeout(() => seen.push(["timeout", storage.getStore()]), 1);
    setImmediate(() => seen.push(["immediate", storage.getStore()]));
    queueMicrotask(() => seen.push(["microtask", storage.getStore()]));
    setTimeout(resolve, 5);
  });
});
seen.push(["lengths", AsyncLocalStorage.length, AsyncResource.length]);
console.log(JSON.stringify(seen));
