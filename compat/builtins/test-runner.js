// node:test: a file that runs alone, and the runner (`node --test`, `kvik test`), with the spec reporter. The case
// writes test files, runs them in a child, and prints the output without durations and stack frames.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const kvik = process.versions.kvik !== undefined;
const folder = mkdtempSync(join(tmpdir(), "kvik-node-test-"));
const write = (name, text) => {
  mkdirSync(join(folder, name, ".."), { recursive: true });
  writeFileSync(join(folder, name), text);
};
const run = (args) => {
  const result = spawnSync(process.execPath, args, {
    cwd: folder,
    encoding: "utf8",
    env: { ...process.env, NO_COLOR: "1" },
  });
  const clean = (text) =>
    text
      .replace(/\(\d+(\.\d+)?ms\)/g, "(Xms)")
      .replace(/duration_ms \d+(\.\d+)?/g, "duration_ms X")
      .split("\n")
      .filter((line) => !/^\s+at /.test(line))
      .join("\n");
  console.log(
    `--- ${args.filter((arg) => arg !== "run" && arg !== "--test" && arg !== "test").join(" ")} exit ${result.status}`,
  );
  console.log(clean(result.stdout));
};

write(
  "math.mjs",
  `import { test, describe, it, before, beforeEach, afterEach, after } from "node:test";
import assert from "node:assert";
const log = [];
before(() => log.push("before"));
beforeEach((t) => log.push("beforeEach " + t.name));
afterEach((t) => log.push("afterEach " + t.name));
after(() => console.log(log.join(", ")));
test("adds", () => assert.strictEqual(1 + 1, 2));
test("fails", () => assert.strictEqual(1 + 1, 3));
test("skipped", { skip: "not now" }, () => {});
test.todo("later");
test("todo that fails", { todo: true }, () => { throw new Error("not yet"); });
test("diagnostic", (t) => t.diagnostic("a note"));
test("callback", (t, done) => setTimeout(done, 1));
describe("suite", () => {
  it("inner", () => {});
  it("inner fail", () => { throw new Error("boom"); });
  describe("nested", () => it("deep", () => {}));
  it.skip("skipped inside");
});
test("subtests", async (t) => {
  await t.test("one", () => {});
  await t.test("two", (t) => t.skip("in the test"));
});
test("plan", (t) => { t.plan(2); t.assert.ok(true); });
test("hook fails", async (t) => {
  t.beforeEach(() => { throw new Error("hook"); });
  await t.test("child", () => {});
});
test("names", (t) => console.log(t.name, t.fullName));
`,
);
write(
  "test/suite.test.mjs",
  `import { test, describe, it } from "node:test";
test("adds", () => {});
describe("suite", () => {
  it("inner", () => {});
  it("inner fail", () => { throw new Error("boom"); });
});
`,
);
write(
  "test/only.test.mjs",
  `import { test } from "node:test";
test("normal", () => {});
test.only("chosen", () => {});
`,
);
write("lib-test.mjs", `import { test } from "node:test";\ntest("by the pattern of its name", () => {});\n`);
write("helper.mjs", `throw new Error("not a test file");\n`);

try {
  run([kvik ? "run" : "", "math.mjs"].filter(Boolean));
  run([kvik ? "run" : "", "test/only.test.mjs"].filter(Boolean));
  run([kvik ? "test" : "--test", "--test-concurrency=1", "--test-name-pattern=adds|inner|chosen|pattern"]);
  run([
    kvik ? "test" : "--test",
    "--test-concurrency=1",
    "--test-skip-pattern=suite",
    "test/only.test.mjs",
    "lib-test.mjs",
  ]);
  run([kvik ? "test" : "--test", "--test-only", "test/only.test.mjs"]);
  run([kvik ? "test" : "--test", "missing.test.mjs"]);
} finally {
  rmSync(folder, { recursive: true, force: true });
}
