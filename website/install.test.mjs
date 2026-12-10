import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const installer = fileURLToPath(new URL("../tools/install.sh", import.meta.url));
const release = "https://github.com/lostcoords/kvik/releases/download/nightly";

/** @param {import("node:test").TestContext} context @returns {object} An isolated release and home. */
function fixture(context) {
  const directory = mkdtempSync(join(tmpdir(), "kvik-install-"));
  context.after(() => rmSync(directory, { recursive: true, force: true }));
  const home = join(directory, "home with spaces");
  const mocks = join(directory, "mocks");
  const packageDir = join(directory, "package");
  for (const path of [home, mocks, packageDir, join(home, ".local/bin")]) mkdirSync(path, { recursive: true });
  writeFileSync(join(home, ".local/bin/kvik"), "old installation");
  writeFileSync(join(packageDir, "kvik"), '#!/bin/sh\n[ "$1" = --version ] || exit 1\necho "kvik test-build"\n', {
    mode: 0o755,
  });
  writeFileSync(join(mocks, "uname"), '#!/bin/sh\ncase "$1" in -s) echo "$TEST_OS";; -m) echo "$TEST_ARCH";; esac\n', {
    mode: 0o755,
  });
  writeFileSync(
    join(mocks, "curl"),
    `#!/bin/bash
set -eu
[ "$1" = --proto ] && [ "$2" = '=https' ] && [ "$3" = --proto-redir ] && [ "$4" = '=https' ] && [ "$5" = -fsSL ] && [ "$6" = -o ] || exit 97
printf '%s\\n' "$8" >> "$TEST_DIRECTORY/requests"
[ "\${TEST_DOWNLOAD_FAIL:-}" != 1 ] || exit 22
cp "$TEST_DIRECTORY/\${8##*/}" "$7"
`,
    { mode: 0o755 },
  );
  return { directory, home, mocks, packageDir };
}

/** @param {object} setup @param {string} target @returns {string} The archive matching CI's layout. */
function archive(setup, target) {
  const name = `kvik-${target}.tar.gz`;
  const path = join(setup.directory, name);
  const packed = spawnSync("tar", ["-czf", path, "-C", setup.packageDir, "kvik"], { encoding: "utf8" });
  assert.equal(packed.status, 0, packed.stderr);
  const digest = createHash("sha256").update(readFileSync(path)).digest("hex");
  writeFileSync(join(setup.directory, "SHA256SUMS"), `${digest}  ${name}\n`);
  return path;
}

/** @param {object} setup @param {object} env @param {string[]} args @returns {object} The installer result. */
function install(setup, env = {}, args = []) {
  return spawnSync("bash", [installer, ...args], {
    env: {
      ...process.env,
      HOME: setup.home,
      PATH: `${setup.mocks}:${process.env.PATH}`,
      TEST_DIRECTORY: setup.directory,
      KVIK_CHANNEL: "nightly",
      TEST_OS: "Linux",
      TEST_ARCH: "x86_64",
      ...env,
    },
    encoding: "utf8",
  });
}

for (const [os, arch, target] of [
  ["Linux", "x86_64", "x86_64-unknown-linux-gnu"],
  ["Linux", "aarch64", "aarch64-unknown-linux-gnu"],
  ["Darwin", "x86_64", "x86_64-apple-darwin"],
  ["Darwin", "arm64", "aarch64-apple-darwin"],
]) {
  test(`installs the nightly archive for ${target}`, (context) => {
    const setup = fixture(context);
    archive(setup, target);
    const result = install(setup, { TEST_OS: os, TEST_ARCH: arch });
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /Installed .*\/kvik \(test-build\)/);
    assert.match(result.stdout, /Add ~\/\.local\/bin to PATH/);
    assert.equal(
      readFileSync(join(setup.directory, "requests"), "utf8"),
      `${release}/SHA256SUMS\n${release}/kvik-${target}.tar.gz\n`,
    );
    const binary = spawnSync(join(setup.home, ".local/bin/kvik"), ["--version"], { encoding: "utf8" });
    assert.equal(binary.status, 0);
    assert.equal(binary.stdout, "kvik test-build\n");
    assert.deepEqual(readdirSync(join(setup.home, ".local")), ["bin"]);
  });
}

for (const failure of [
  "checksum mismatch",
  "missing checksum",
  "download failure",
  "broken archive",
  "binary failure",
]) {
  test(`preserves the installed binary after a ${failure}`, (context) => {
    const setup = fixture(context);
    if (failure === "binary failure") writeFileSync(join(setup.packageDir, "kvik"), "#!/bin/sh\nexit 1\n");
    const path = archive(setup, "x86_64-unknown-linux-gnu");
    if (failure === "checksum mismatch") writeFileSync(path, "corrupt download");
    if (failure === "missing checksum") writeFileSync(join(setup.directory, "SHA256SUMS"), "");
    if (failure === "broken archive") {
      writeFileSync(path, "not a tar archive");
      const digest = createHash("sha256").update(readFileSync(path)).digest("hex");
      writeFileSync(join(setup.directory, "SHA256SUMS"), `${digest}  kvik-x86_64-unknown-linux-gnu.tar.gz\n`);
    }
    const result = install(setup, { TEST_DOWNLOAD_FAIL: failure === "download failure" ? "1" : "0" });
    assert.notEqual(result.status, 0);
    const messages = {
      "checksum mismatch": /does not match its checksum/,
      "missing checksum": /does not match its checksum/,
      "download failure": /cannot download/,
      "broken archive": /not a kvik package/,
      "binary failure": /does not run on this machine/,
    };
    assert.match(result.stderr, messages[failure]);
    assert.equal(readFileSync(join(setup.home, ".local/bin/kvik"), "utf8"), "old installation");
    assert.deepEqual(readdirSync(join(setup.home, ".local")), ["bin"]);
  });
}

test("installs a local archive without selecting a release channel", (context) => {
  const setup = fixture(context);
  const path = archive(setup, "x86_64-unknown-linux-gnu");
  const result = install(setup, { KVIK_CHANNEL: "preview" }, [path]);
  assert.equal(result.status, 0, result.stderr);
  assert.ok(!readdirSync(setup.directory).includes("requests"));
});

for (const env of [{ TEST_OS: "Windows_NT" }, { TEST_ARCH: "riscv64" }]) {
  test(`rejects an unsupported platform ${JSON.stringify(env)}`, (context) => {
    const setup = fixture(context);
    const result = install(setup, env);
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /no package for/);
    assert.ok(!readdirSync(setup.directory).includes("requests"));
  });
}

test("selects the checksum for the exact archive name", (context) => {
  const setup = fixture(context);
  archive(setup, "x86_64-unknown-linux-gnu");
  const path = join(setup.directory, "SHA256SUMS");
  const checksums = readFileSync(path, "utf8");
  writeFileSync(path, `${checksums}${checksums.trimEnd()}.sig\n`);
  const result = install(setup);
  assert.equal(result.status, 0, result.stderr);
});

for (const channel of ["", "stable"]) {
  test(`installs the stable release with ${channel ? "an explicit channel" : "the default channel"}`, (context) => {
    const setup = fixture(context);
    archive(setup, "x86_64-unknown-linux-gnu");
    const result = install(setup, { KVIK_CHANNEL: channel });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(
      readFileSync(join(setup.directory, "requests"), "utf8"),
      "https://github.com/lostcoords/kvik/releases/latest/download/SHA256SUMS\n" +
        "https://github.com/lostcoords/kvik/releases/latest/download/kvik-x86_64-unknown-linux-gnu.tar.gz\n",
    );
  });
}

test("rejects an unknown channel before downloading", (context) => {
  const setup = fixture(context);
  const result = install(setup, { KVIK_CHANNEL: "preview" });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /KVIK_CHANNEL must be stable or nightly/);
  assert.ok(!readdirSync(setup.directory).includes("requests"));
  assert.equal(readFileSync(join(setup.home, ".local/bin/kvik"), "utf8"), "old installation");
  assert.deepEqual(readdirSync(join(setup.home, ".local")), ["bin"]);
});

test("does not fall back to nightly when stable is unavailable", (context) => {
  const setup = fixture(context);
  const result = install(setup, { KVIK_CHANNEL: "", TEST_DOWNLOAD_FAIL: "1" });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /cannot download/);
  assert.equal(
    readFileSync(join(setup.directory, "requests"), "utf8"),
    "https://github.com/lostcoords/kvik/releases/latest/download/SHA256SUMS\n",
  );
  assert.equal(readFileSync(join(setup.home, ".local/bin/kvik"), "utf8"), "old installation");
});
