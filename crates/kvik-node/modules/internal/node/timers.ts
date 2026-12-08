/**
 * The timer globals of Node: `setTimeout`, `setInterval`, and `setImmediate` give a `Timeout` or an `Immediate` handle,
 * with `ref`, `unref`, and `hasRef`, on the timers of the engine.
 */

import { importSync, referenceImmediate, referenceTimer } from "kvik:internal/native";
import type * as Validators from "kvik:internal/node/validators";

const engine = {
  setTimeout: globalThis.setTimeout as unknown as (callback: () => void, delay: unknown) => number,
  setInterval: globalThis.setInterval as unknown as (callback: () => void, delay: unknown) => number,
  clearTimeout: globalThis.clearTimeout as unknown as (id: number) => void,
  setImmediate: globalThis.setImmediate as unknown as (callback: () => void) => number,
  clearImmediate: globalThis.clearImmediate as unknown as (id: number) => void,
};

/** A timer of `setTimeout` or `setInterval`. `refresh` starts its delay again, also after it ran once. */
export class Timeout {
  readonly #run: () => void;
  readonly #delay: unknown;
  readonly #repeat: boolean;
  #id = 0;
  #referenced = true;
  #cleared = false;

  constructor(callback: (...args: unknown[]) => void, delay: unknown, args: unknown[], repeat: boolean) {
    this.#run = () => callback.apply(this, args);
    this.#delay = delay;
    this.#repeat = repeat;
    this.#start();
  }

  #start(): void {
    this.#id = (this.#repeat ? engine.setInterval : engine.setTimeout)(this.#run, this.#delay);
    if (!this.#referenced) referenceTimer(this.#id, false);
  }

  ref(): this {
    this.#referenced = true;
    referenceTimer(this.#id, true);
    return this;
  }

  unref(): this {
    this.#referenced = false;
    referenceTimer(this.#id, false);
    return this;
  }

  hasRef(): boolean {
    return this.#referenced;
  }

  refresh(): this {
    if (!this.#cleared) {
      engine.clearTimeout(this.#id);
      this.#start();
    }
    return this;
  }

  close(): this {
    this.#cleared = true;
    engine.clearTimeout(this.#id);
    return this;
  }

  [Symbol.toPrimitive](): number {
    return this.#id;
  }

  [Symbol.dispose](): void {
    this.close();
  }
}

/** An immediate of `setImmediate`. */
export class Immediate {
  readonly #id: number;
  #referenced = true;

  constructor(callback: (...args: unknown[]) => void, args: unknown[]) {
    this.#id = engine.setImmediate(() => callback.apply(this, args));
  }

  ref(): this {
    this.#referenced = true;
    referenceImmediate(this.#id, true);
    return this;
  }

  unref(): this {
    this.#referenced = false;
    referenceImmediate(this.#id, false);
    return this;
  }

  hasRef(): boolean {
    return this.#referenced;
  }

  [Symbol.dispose](): void {
    engine.clearImmediate(this.#id);
  }
}

/** Throw the `ERR_INVALID_ARG_TYPE` of Node for a callback that is no function. The checks load only then. */
function checkCallback(callback: unknown): void {
  if (typeof callback !== "function") {
    const validators: typeof Validators = importSync("kvik:internal/node/validators");
    validators.validateFunction(callback, "callback");
  }
}

export function setTimeout<A extends unknown[]>(callback: (...args: A) => void, delay?: number, ...args: A): Timeout {
  checkCallback(callback);
  return new Timeout(callback as (...args: unknown[]) => void, delay, args, false);
}

export function setInterval<A extends unknown[]>(callback: (...args: A) => void, delay?: number, ...args: A): Timeout {
  checkCallback(callback);
  return new Timeout(callback as (...args: unknown[]) => void, delay, args, true);
}

/** Stop a timer, given as its handle or as the number of the handle. Anything else does nothing. */
export function clearTimeout(timer?: Timeout | string | number | null): void {
  if (timer instanceof Timeout) timer.close();
  else if (typeof timer === "number" || typeof timer === "string") engine.clearTimeout(Number(timer));
}

/** `clearTimeout` under the name of Node. */
export function clearInterval(timer?: Timeout | string | number | null): void {
  clearTimeout(timer);
}

export function setImmediate<A extends unknown[]>(callback: (...args: A) => void, ...args: A): Immediate {
  checkCallback(callback);
  return new Immediate(callback as (...args: unknown[]) => void, args);
}

/** Stop an immediate. Anything but an `Immediate` does nothing. */
export function clearImmediate(immediate?: Immediate | null): void {
  if (immediate instanceof Immediate) immediate[Symbol.dispose]();
}

/** `util.promisify` of `setTimeout` and `setImmediate` gives their versions of `node:timers/promises`, loaded at use. */
for (const timer of [setTimeout, setImmediate]) {
  Object.defineProperty(timer, Symbol.for("nodejs.util.promisify.custom"), {
    enumerable: true,
    get: () => importSync<Record<string, unknown>>("node:timers/promises")[timer.name],
  });
}

Object.assign(globalThis, { setTimeout, setInterval, clearTimeout, clearInterval, setImmediate, clearImmediate });
