---
name: verify-kvik
description: Drive the real kvik binary (the CLI of this repo, a JavaScript and TypeScript runtime) from a shell and prove a behavior with evidence — kvik run, exit codes, kvik:fs, kvik:process, fetch, kvik test, kvik compile. Use after a change to kvik, before calling the work done, or to reproduce a bug the way a user meets it. Not for kvik:tui screens yet (needs tmux, KVIK-1).
---

# verify-kvik

kvik is a short-lived CLI: there is no server to keep alive. Build the binary once, then run each drive in its own
scratch folder with its own cache, through the helper. Each drive keeps its evidence in `target/verify-kvik/<run>/`.
Unit tests (`mise run test`) prove the code; this skill proves what a user sees from the binary.

All commands run from the repository root. Short name for the helper:

```sh
V=.agents/skills/verify-kvik/scripts/verify-kvik
```

## Launch

```sh
$V build            # mise exec -- cargo build -p kvik-cli: target/debug/kvik
$V build --release  # target/release/kvik; then set KVIK_BIN=$PWD/target/release/kvik for every call
$V new-run          # makes target/verify-kvik/<run>/ and prints it; later calls use this run
```

Ready means `$V doctor` prints no `FAIL`. Teardown is `$V cleanup` (see Cleanup). Two runs can go side by side: each
run and each case has its own folder and cache, and `serve` takes `--port`.

## Doctor

```sh
$V doctor
```

Read-only. It checks that the binary exists and runs (`kvik --version`), that no source file under `crates/` is newer
than the binary (else: `$V build`), the commit and whether `crates/` has uncommitted changes, the current run, and that
each server of the run still answers. Run it first, and again whenever a result looks wrong.

## Drive

1. Make the scratch folder of a case and write the program into it:
   ```sh
   W=$($V workdir run-args)
   cat >"$W/main.ts" <<'EOF'
   import { args } from "kvik:process";
   console.log(JSON.stringify(args));
   EOF
   ```
2. Drive it. Everything after `--` runs in the scratch folder, with the built `kvik` first on `PATH` and
   `XDG_CACHE_HOME` in the case folder:
   ```sh
   $V drive run-args --expect-code 0 -- kvik run main.ts a "b c"
   ```
   `--expect-code N` prints `PASS` or `FAIL` and makes the helper exit 1 on a mismatch. `--stdin FILE` gives stdin.
   A drive can run any program, such as a compiled executable: `$V drive compile -- ./app x`.
3. Read the summary: the exit code, stdout, stderr, the files written, and the evidence folder.

For fetch, start a local server first: `$V serve` (port 8766, body `hello from verify-kvik`, `python3`), or
`$V serve --port N`. The feature files in [features/](features/README.md) hold the recipe of each feature.

## Evidence

Each drive writes `target/verify-kvik/<run>/<case>/<step>/`: `command.txt` (the command and its folder),
`stdout.txt`, `stderr.txt`, `exit-code.txt`, `duration.txt`, `files-before.txt`, `files-after.txt`,
`files-written.txt`, and a copy of each written file up to 1 MB in `written/`. `run.txt` names the binary, its version,
and the commit.

Proof standards:

- Drive the real binary as a user does: `kvik run`, `kvik test`, `kvik compile`, or a compiled program. Never prove a
  behavior through an internal module (`kvik:internal/*`) or a test hook.
- A proof shows the action and the resulting state: the command, its output, its exit code, and each side effect.
  Check a side effect with a second drive that reads it (a file, a process output), not only from the first output.
- Prove a failure path too: the error text and the exit code a user gets.
- Network: prefer `$V serve`; a public URL proves TLS but can fail for reasons outside kvik. Say which one you used.
- Report what you did not drive and why. A skipped entry point is not verified through another one.

## Cleanup

```sh
$V cleanup          # the current run; or: $V cleanup target/verify-kvik/<run>
```

It stops the servers that this run started (by their pid files, never by name), and removes the `work/` and `cache/`
folders. The evidence stays in `target/verify-kvik/<run>/`. Remove old runs by hand when they are no longer needed.

## Helpers

`scripts/verify-kvik` is the only helper; `$V --help` prints its commands: `build`, `doctor`, `new-run`, `workdir`,
`drive`, `serve`, `cleanup`, `path`. It needs bash, git, mise, shasum, and python3 with curl for `serve`.

## Gaps

- kvik:tui screens need a terminal driver (tmux), which waits for KVIK-1. Until then, prove a screen with the tests of
  `crates/kvik-tui` and say that the screen was not driven.
