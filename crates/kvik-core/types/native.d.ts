declare module "kvik:internal/native" {
  /** Send an entry of `console` to the console function of the host. */
  export function writeConsole(level: "debug" | "info" | "warn" | "error", text: string): void;

  /** Call `callback` with `args` before the next promise jobs, as `process.nextTick`. */
  export function nextTick<A extends unknown[]>(callback: (...args: A) => void, ...args: A): void;

  /** The async context of the running code, which each timer, immediate, tick, and completion takes at its set. */
  export function asyncContext(): unknown;

  /** Make `context` the async context of the running code, until the callback around it ends. */
  export function setAsyncContext(context: unknown): void;

  /** Make the timer `id` of `setTimeout` or `setInterval` keep the loop alive or not, as `ref` and `unref` do. */
  export function referenceTimer(id: number, referenced: boolean): void;

  /** Make the immediate `id` of `setImmediate` keep the loop alive or not, as `ref` and `unref` do. */
  export function referenceImmediate(id: number, referenced: boolean): void;

  /** Synchronously load and evaluate a synchronous module, returning its namespace object. */
  export function importSync<T = Record<string, unknown>>(name: string): T;

  /** The file that the file `base` requires as `name`, a built-in name such as `node:fs`, or `undefined` for none. */
  export function resolveModule(name: string, base: string): string | undefined;

  /** How the file `path` runs: `detect` is a `.js` file of a package with no `"type"`. */
  export function moduleFormat(path: string): "module" | "commonjs" | "detect" | "json" | "other";

  /** The text of the module file `path`, without a byte order mark. */
  export function readModule(path: string): string;

  /** The function of `source`, the source of the CommonJS file `filename` in the module wrapper. */
  export function compileCommonJs(
    source: string,
    filename: string,
  ): (exports: unknown, require: unknown, module: unknown, __filename: string, __dirname: string) => void;

  /** Whether `source` has the syntax of an ES module: `import`, `export`, `import.meta`, or a top-level `await`. */
  export function detectModule(source: string): boolean;

  /** The names of the modules of Node, without the prefix `node:`. */
  export function builtinNames(): string[];
}
