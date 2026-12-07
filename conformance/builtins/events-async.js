// node:events once and on, with an EventEmitter, an EventTarget, an error, and an AbortSignal.
import { EventEmitter, on, once } from "node:events";

const seen = [];
const show = (error) => [error.name, error.code, error.message];
const emitter = new EventEmitter();
setTimeout(() => emitter.emit("ready", 1, 2), 1);
seen.push(await once(emitter, "ready"));
setTimeout(() => emitter.emit("error", new Error("failed")), 1);
seen.push(await once(emitter, "ready").catch(show));
seen.push([emitter.listenerCount("ready"), emitter.listenerCount("error")]);
const target = new EventTarget();
setTimeout(() => target.dispatchEvent(new Event("go")), 1);
const [event] = await once(target, "go");
seen.push([event.type, event instanceof Event]);
const aborted = new AbortController();
aborted.abort("why");
seen.push(await once(emitter, "x", { signal: aborted.signal }).catch((error) => [...show(error), error.cause]));
const later = new AbortController();
setTimeout(() => later.abort(), 1);
seen.push(await once(emitter, "x", { signal: later.signal }).catch(show));
seen.push(emitter.listenerCount("x"));
try {
  await once(emitter, "x", { signal: "no" });
} catch (error) {
  seen.push(show(error));
}
const stream = new EventEmitter();
setTimeout(() => {
  stream.emit("data", "a");
  stream.emit("data", "b", "c");
  stream.emit("end");
}, 1);
const chunks = [];
for await (const args of on(stream, "data", { close: ["end"] })) chunks.push(args);
seen.push(chunks, stream.listenerCount("data"), stream.listenerCount("end"));
const failing = new EventEmitter();
setTimeout(() => failing.emit("error", new Error("broken")), 1);
try {
  for await (const args of on(failing, "data")) seen.push(args);
} catch (error) {
  seen.push(show(error));
}
const stopped = new EventEmitter();
setTimeout(() => stopped.emit("data", 1), 1);
for await (const args of on(stopped, "data")) {
  seen.push(args);
  break;
}
seen.push(stopped.listenerCount("data"));
console.log(JSON.stringify(seen));
