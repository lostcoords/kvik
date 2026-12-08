import assert from "node:assert/strict";
import { mkdtemp, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";

test("a written file appears as a file entry", async (t) => {
  const folder = (await mkdtemp(join(tmpdir(), "kvik-example-"))).toString();
  t.after(async () => {
    await rm(folder, { recursive: true, force: true });
  });

  await writeFile(join(folder, "hello.txt"), "Hello, kvik.\n");
  const entries = await readdir(folder, { withFileTypes: true });

  assert.equal(entries.length, 1);
  assert.equal(entries[0]?.name, "hello.txt");
  assert.equal(entries[0]?.isFile(), true);
});
