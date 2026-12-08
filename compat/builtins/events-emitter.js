// node:events EventEmitter.
import EventEmitter, { on, once } from "node:events";

const emitter = new EventEmitter();
emitter.on("a", (x, y) => console.log("a1", x, y));
emitter.prependListener("a", () => console.log("a0"));
emitter.once("a", () => console.log("a once"));
console.log(emitter.emit("a", 1, 2), emitter.emit("a", 3, 4), emitter.emit("none"));
console.log(
  emitter.listenerCount("a"),
  emitter.eventNames(),
  emitter.getMaxListeners(),
  EventEmitter.defaultMaxListeners,
);
const handler = () => {};
emitter.on("b", handler).off("b", handler);
console.log(emitter.listenerCount("b"), emitter.rawListeners("a").length);
try {
  emitter.emit("error", new Error("unhandled error event"));
} catch (error) {
  console.log(error.message);
}
try {
  emitter.emit("error", "string");
} catch (error) {
  console.log(error.code, error.message);
}
emitter.on("newListener", (name) => console.log("newListener", name));
emitter.on("c", () => {});
const later = new EventEmitter();
setTimeout(() => later.emit("ready", "value", 2), 1);
console.log(await once(later, "ready"));
class Child extends EventEmitter {}
console.log(new Child() instanceof EventEmitter, EventEmitter.EventEmitter === EventEmitter, typeof on);
emitter.removeAllListeners();
console.log(emitter.eventNames());
