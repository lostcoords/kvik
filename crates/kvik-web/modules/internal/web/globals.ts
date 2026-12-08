/**
 * The web globals: `console` and `performance` at once, and the classes, which load with their module at their first
 * use.
 */

import { importSync } from "kvik:internal/native";
import { console } from "kvik:internal/web/console";

const engineNow = globalThis.performance.now.bind(globalThis.performance);
const timeOrigin = Date.now() - engineNow();
const performance: typeof globalThis.performance = Object.freeze({
  timeOrigin,
  now: (): number => engineNow(),
  toJSON: () => ({ timeOrigin }),
});

const objects = { console, performance } satisfies {
  console: typeof globalThis.console;
  performance: typeof globalThis.performance;
};

/**
 * Install `value` as the global `name`, as Web IDL does: a property that a script can replace, so writable,
 * configurable, and not enumerable. It gives whether it could: a frozen or sealed `globalThis` keeps what it has.
 */
function define(name: string, value: unknown): boolean {
  return Reflect.defineProperty(globalThis, name, { value, writable: true, enumerable: false, configurable: true });
}

/**
 * Install each export `names` of the built-in `module` as a global that loads the module at its first use, so a
 * program that does not use it does not pay for it. The first read or write turns it into the global of `define`; on a
 * frozen `globalThis` it stays the accessor and gives the value of the module.
 *
 * @param module The built-in module.
 * @param names The names of its exports.
 */
export function lazy(module: string, names: readonly string[]): void {
  for (const name of names) {
    Object.defineProperty(globalThis, name, {
      get: () => {
        const value = importSync<Record<string, unknown>>(module)[name];
        define(name, value);
        return value;
      },
      set: (value: unknown) => {
        define(name, value);
      },
      enumerable: false,
      configurable: true,
    });
  }
}

for (const [name, value] of Object.entries(objects)) define(name, value);
lazy("kvik:internal/web/events", ["AbortController", "AbortSignal", "CustomEvent", "Event", "EventTarget"]);
lazy("kvik:internal/web/encoding", ["TextDecoder", "TextEncoder"]);
lazy("kvik:internal/web/streams", ["ReadableStream", "ReadableStreamDefaultController", "ReadableStreamDefaultReader"]);
lazy("kvik:internal/web/url", ["URL", "URLSearchParams"]);
