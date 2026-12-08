import assert from "node:assert";
import strict, { equal } from "node:assert/strict";

/** Uppercase a value after a truth assertion. */
function uppercase(value: string | undefined): string {
  assert(value);
  return value.toUpperCase();
}

/** Read a property after a deep assertion. */
function label(value: unknown): string {
  strict.deepStrictEqual(value, { label: "ok" });
  return value.label;
}

/** Read a string after a named strict assertion. */
function repeated(value: unknown): string {
  equal(value, "ok" as string);
  return value.repeat(2);
}

assert.throws(() => uppercase(undefined));
strict.throws(() => label({ label: 1 }));
strict.throws(() => repeated(1));

const host = globalThis as typeof globalThis & { result: string };
host.result = [uppercase("ok"), label({ label: "ok" }), repeated("ok")].join(" ");
