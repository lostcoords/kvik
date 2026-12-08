/**
 * The getter of `Error.prototype.stack` that puts `Name: message` before the frames, as V8 does for Node, and the same
 * line for `Error.captureStackTrace`. QuickJS-NG keeps only the frames, so the getter adds the line when a program reads
 * the stack, and an error that nobody reads costs nothing more. A stack that a program sets is an own property, as in
 * Node. `Runtime::new` imports it, as bytecode, before any other module.
 */

const { get } = Object.getOwnPropertyDescriptor(Error.prototype, "stack") as { get: (this: unknown) => unknown };

/** Whether `stack` holds only frames, as QuickJS-NG gives it. */
const frames = (stack: unknown): stack is string =>
  typeof stack === "string" && (stack === "" || /^\s+at /.test(stack));

/** The first line of the stack of `error`, as V8 writes it. */
function head(error: { name?: unknown; message?: unknown }): string {
  const name = error.name === undefined ? "Error" : String(error.name);
  const message = error.message === undefined ? "" : String(error.message);
  return name === "" ? message : message === "" ? name : `${name}: ${message}`;
}

const withHead = (error: object, stack: string): string => (stack === "" ? head(error) : `${head(error)}\n${stack}`);

Object.defineProperty(Error.prototype, "stack", {
  configurable: true,
  get(this: object) {
    const stack = Reflect.apply(get, this, []);
    return frames(stack) ? withHead(this, stack) : stack;
  },
  set(this: object, value: unknown) {
    Object.defineProperty(this, "stack", { value, writable: true, enumerable: false, configurable: true });
  },
});

const capture = Error.captureStackTrace;
Object.defineProperty(Error, "captureStackTrace", {
  writable: true,
  configurable: true,
  value: function captureStackTrace(target: object, ...rest: unknown[]) {
    Reflect.apply(capture, Error, [target, ...rest]);
    const stack: unknown = Object.getOwnPropertyDescriptor(target, "stack")?.value;
    if (frames(stack)) {
      Object.defineProperty(target, "stack", {
        value: withHead(target, stack),
        writable: true,
        enumerable: false,
        configurable: true,
      });
    }
  },
});
