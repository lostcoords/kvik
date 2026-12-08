import assert from "node:assert/strict";
import { relative, resolve } from "node:path";
import test from "node:test";

test("a relative path resolves back to its target", () => {
  const base = resolve("workspace");
  const target = resolve(base, "commands", "status.ts");

  assert.equal(resolve(base, relative(base, target)), target);
});
