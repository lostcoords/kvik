import assert from "node:assert/strict";
import test from "node:test";
import { cat } from "./todocat.ts";

test("the cat says the text", () => {
  const lines = cat("^.^", "hi").split("\n");
  assert.equal(lines[1], "( ^.^ ) hi");
});
