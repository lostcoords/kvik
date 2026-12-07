// AsyncLocalStorage follows its run, AsyncResource.bind, and the callbacks of timers, immediates, microtasks, and
// node:fs.
import { AsyncLocalStorage, AsyncResource } from "node:async_hooks";
import { readFile } from "node:fs";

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
    setImmediate(() => {
      seen.push(["immediate", storage.getStore()]);
      setTimeout(() => seen.push(["timeout", storage.getStore()]), 1);
    });
    queueMicrotask(() => seen.push(["microtask", storage.getStore()]));
    setTimeout(resolve, 20);
  });
});
await new Promise((resolve) => {
  setTimeout(() => storage.enterWith("entered"), 1);
  setTimeout(() => {
    seen.push(["after a callback that entered", storage.getStore()]);
    resolve();
  }, 5);
});
seen.push(
  await new Promise((resolve) =>
    storage.run(9, () => readFile(import.meta.filename, () => resolve(["readFile callback", storage.getStore()]))),
  ),
);
await new Promise((resolve) => {
  (async () => {
    await null;
    storage.enterWith("job");
  })();
  queueMicrotask(() => storage.enterWith("microtask"));
  setTimeout(() => {
    Promise.resolve().then(() => {
      seen.push(["after a job that entered", storage.getStore()]);
      resolve();
    });
  }, 1);
});
await new Promise((resolve) =>
  storage.run("interval", () => {
    let runs = 0;
    const id = setInterval(() => {
      seen.push(["interval", storage.getStore()]);
      storage.enterWith("in the interval");
      runs += 1;
      if (runs === 2) {
        clearInterval(id);
        resolve();
      }
    }, 1);
  }),
);
await new Promise((resolve) =>
  queueMicrotask(function () {
    seen.push(["microtask this", this === globalThis]);
    resolve();
  }),
);
seen.push(["lengths", AsyncLocalStorage.length, AsyncResource.length]);
console.log(JSON.stringify(seen));
