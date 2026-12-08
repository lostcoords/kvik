// AbortController, AbortSignal, and the events of EventTarget.
const controller = new AbortController();
const { signal } = controller;
signal.addEventListener("abort", () => console.log("abort event", signal.aborted, signal.reason.name));
console.log(signal.aborted, signal.reason);
controller.abort();
controller.abort();
console.log(signal.aborted, signal.reason.name, signal.reason.message, signal.reason.code);
try {
  signal.throwIfAborted();
} catch (error) {
  console.log(error.name);
}
console.log(AbortSignal.abort("why").reason, AbortSignal.abort().aborted);
const keepAlive = setTimeout(() => {}, 1000);
const timeout = AbortSignal.timeout(5);
await new Promise((resolve) => timeout.addEventListener("abort", resolve));
clearTimeout(keepAlive);
console.log(timeout.reason.name, timeout.reason.message);
const any = AbortSignal.any([new AbortController().signal, AbortSignal.abort("any")]);
console.log(any.aborted, any.reason);
const target = new EventTarget();
target.addEventListener("ping", (event) => console.log(event.type, event instanceof Event, event.target === target), {
  once: true,
});
target.dispatchEvent(new Event("ping"));
target.dispatchEvent(new Event("ping"));
const custom = new CustomEvent("c", { detail: { n: 1 } });
console.log(custom.detail);
