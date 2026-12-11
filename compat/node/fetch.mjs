/**
 * Bun-style upstream Node.js test fetcher and promotion runner.
 *
 * Fetches `test/parallel/test-*.js` from the upstream nodejs/node repository at a pinned tag,
 * runs each test on both Node and kvik, and with `--promote` copies passing tests into
 * `compat/node/parallel/` while recording the upstream tag in `compat/node/VERSION`.
 *
 * Usage:
 *   node compat/node/fetch.js [--tag v22.14.0] [--promote] <test-file.js> ...
 */

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const folder = import.meta.dirname;
const root = path.dirname(path.dirname(folder));
const parallelDir = path.join(folder, "parallel");
const stagingDir = path.join(root, "target", "compat", "node-staging");
const versionFile = path.join(folder, "VERSION");
const defaultTag = existsSync(versionFile) ? readFileSync(versionFile, "utf8").trim() : "v22.14.0";

const parsed = parseArgs({
  allowPositionals: true,
  options: {
    tag: { type: "string", default: defaultTag },
    promote: { type: "boolean", default: false },
    kvik: { type: "string", default: process.env.KVIK ?? path.join(root, "target", "debug", "kvik") },
    node: { type: "string", default: process.env.NODE ?? "node" },
    timeout: { type: "string", default: "15" },
  },
});

const files = parsed.positionals;
if (files.length === 0) {
  console.error("Usage: node compat/node/fetch.js [--tag v22.14.0] [--promote] <test-name.js> ...");
  process.exit(2);
}

const tag = parsed.values.tag;
const timeoutMs = Number(parsed.values.timeout) * 1000;

/** Run one test file under `binary` and return `{ code, stderr }`. */
function runTest(binary, file, cwd) {
  return new Promise((resolve) => {
    const child = spawn(binary, [file], { cwd, stdio: ["ignore", "pipe", "pipe"] });
    const err = [];
    let timedOut = false;
    child.stderr.on("data", (chunk) => err.push(chunk));
    const timer = setTimeout(() => {
      timedOut = true;
      child.kill("SIGKILL");
    }, timeoutMs);
    child.on("close", (code) => {
      clearTimeout(timer);
      resolve({ code: timedOut ? null : code, stderr: Buffer.concat(err).toString("utf8") });
    });
  });
}

mkdirSync(parallelDir, { recursive: true });
rmSync(stagingDir, { recursive: true, force: true });
mkdirSync(stagingDir, { recursive: true });

let promoted = 0;
let passed = 0;
for (const name of files) {
  const filename = name.endsWith(".js") ? name : `${name}.js`;
  const url = `https://raw.githubusercontent.com/nodejs/node/${tag}/test/parallel/${filename}`;
  const response = await fetch(url);
  if (!response.ok) {
    console.log(`FETCH  ${filename}  HTTP ${response.status} (${url})`);
    continue;
  }
  const source = await response.text();
  const staged = path.join(stagingDir, filename);
  writeFileSync(staged, source);
  const target = path.join(parallelDir, filename);
  writeFileSync(target, source);

  const nodeResult = await runTest(parsed.values.node, target, folder);
  if (nodeResult.code !== 0) {
    rmSync(target, { force: true });
    console.log(`SKIP   ${filename}  node exit=${nodeResult.code}: ${nodeResult.stderr.split("\n")[0] ?? ""}`);
    continue;
  }
  const kvikResult = await runTest(parsed.values.kvik, target, folder);
  if (kvikResult.code === 0) {
    passed += 1;
    if (parsed.values.promote) {
      promoted += 1;
      console.log(`PROMOTE ${filename}`);
    } else {
      rmSync(target, { force: true });
      console.log(`PASS   ${filename}`);
    }
  } else {
    rmSync(target, { force: true });
    console.log(`FAIL   ${filename}  kvik exit=${kvikResult.code}: ${kvikResult.stderr.split("\n")[0] ?? ""}`);
  }
}

if (parsed.values.promote && promoted > 0) {
  writeFileSync(versionFile, `${tag}\n`);
  console.log(`\nPromoted ${promoted} test(s) from nodejs/node ${tag} into compat/node/parallel/.`);
} else {
  console.log(`\n${passed}/${files.length} passed on kvik (pass --promote to save).`);
}
