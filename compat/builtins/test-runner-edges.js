// node:test: hooks that throw run once, timeouts, the callback `done`, a subtest after its parent ended, and
// `--test-only` on a file without `only`. The case runs test files in a child and prints the output without durations
// and stack frames.
import { spawnSync } from "node:child_process";
import { mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const kvik = process.versions.kvik !== undefined;
const folder = realpathSync(mkdtempSync(join(tmpdir(), "kvik-node-test-edges-")));
const run = (label, args) => {
  const result = spawnSync(process.execPath, args, {
    cwd: folder,
    encoding: "utf8",
    env: { ...process.env, NO_COLOR: "1" },
  });
  const text = result.stdout
    .replace(/\(\d+(\.\d+)?ms\)/g, "(Xms)")
    .replace(/duration_ms \d+(\.\d+)?/g, "duration_ms X")
    .split("\n")
    .filter((line) => !/^\s+at /.test(line))
    .join("\n")
    .replaceAll(folder, "<folder>");
  console.log(`--- ${label} exit ${result.status}\n${text}`);
};
const alone = (file) => (kvik ? ["run", file] : [file]);
const runner = (...args) => (kvik ? ["test", ...args] : ["--test", ...args]);

writeFileSync(
  join(folder, "hooks.mjs"),
  `import { test, describe, it, afterEach, after } from "node:test";
const runs = { afterEach: 0, after: 0, tBefore: 0, tAfter: 0 };
process.on("exit", () => console.log(JSON.stringify(runs)));
afterEach(() => { runs.afterEach++; throw new Error("afterEach"); });
after(() => { runs.after++; throw new Error("after"); });
test("one", () => {});
test("before of a test", async (t) => {
  t.before(() => { runs.tBefore++; throw new Error("before"); });
  t.after(() => { runs.tAfter++; throw new Error("t.after"); });
  await t.test("a", () => {});
  await t.test("b", () => {});
});
`,
);
writeFileSync(
  join(folder, "timeouts.mjs"),
  `import { test, describe, it } from "node:test";
test("never settles", { timeout: 50 }, () => new Promise(() => {}));
test("after it", () => {});
`,
);
writeFileSync(
  join(folder, "suite-timeout.test.mjs"),
  `import { describe, it } from "node:test";
describe("suite", () => {
  it("slow", () => new Promise((resolve) => setTimeout(resolve, 300)));
  it("fast", () => {});
});
`,
);
writeFileSync(
  join(folder, "done.mjs"),
  `import { test } from "node:test";
test("done twice", (t, done) => { done(); done(); });
test("promise and done", async (t, done) => { done(); });
test("done once", (t, done) => { setTimeout(done, 1); });
`,
);
writeFileSync(
  join(folder, "late.mjs"),
  `import { test } from "node:test";
test("parent", (t) => { setTimeout(() => t.test("late child", () => {}), 20); });
test("keeps the loop", () => new Promise((resolve) => setTimeout(resolve, 60)));
`,
);
writeFileSync(join(folder, "plain.test.mjs"), `import { test } from "node:test";\ntest("plain", () => {});\n`);
writeFileSync(
  join(folder, "only.test.mjs"),
  `import { test } from "node:test";\ntest("normal", () => {});\ntest.only("chosen", () => {});\n`,
);

try {
  run("hooks", alone("hooks.mjs"));
  run("timeouts", alone("timeouts.mjs"));
  run("done", alone("done.mjs"));
  run("late", alone("late.mjs"));
  run("--test-timeout through a suite", runner("--test-timeout=60", "suite-timeout.test.mjs"));
  run("--test-only without only", runner("--test-concurrency=1", "--test-only", "plain.test.mjs", "only.test.mjs"));
} finally {
  rmSync(folder, { recursive: true, force: true });
}
