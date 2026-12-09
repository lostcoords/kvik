import assert from "node:assert/strict";
import test from "node:test";
import { catsay, todos } from "./todocat.ts";

test("finds TODO and FIXME lines", () => {
  const text = "let a = 1;\n// TODO: read the config\n// FIXME: retry";

  assert.deepEqual(todos(text), ["2: // TODO: read the config", "3: // FIXME: retry"]);
});

test("the bubble fits the text", () => {
  assert.deepEqual(catsay("hi", "^.^").split("\n").slice(0, 3), [" ----", "< hi >", " ----"]);
});
