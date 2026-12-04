---
name: verify-kvik
description: Drive the real kvik binary (the CLI of this repo, a JavaScript and TypeScript runtime) from a shell and prove a behavior with evidence — kvik run, exit codes, kvik:fs, kvik:process, fetch, kvik test, kvik compile. Use after a change to kvik, before calling the work done, or to reproduce a bug the way a user meets it. Not for kvik:tui screens yet (needs tmux, KVIK-1).
---

# verify-kvik

kvik is a short-lived CLI, so there is no server to keep alive. Build once, then run each drive in its own scratch
folder through the helper. kvik:tui screens are not covered yet. Run every command from the repository root:

```sh
V=.agents/skills/verify-kvik/scripts/verify-kvik
```

## Launch

```sh
$V build     # target/debug/kvik (needs bash, git, mise, python3)
$V new-run   # makes target/verify-kvik/<run>/; later calls use this run
```

## Doctor

`$V doctor` is read-only: it checks that the binary runs and that no source file under `crates/` is newer than it.
Run it first.

## Drive

Write the program into the scratch folder of a case, then drive it. The command runs in that folder, with the built
`kvik` first on `PATH`:

```sh
W=$($V workdir run-args)
echo 'import { args } from "kvik:process"; console.log(JSON.stringify(args));' >"$W/main.ts"
$V drive run-args --expect-code 0 -- kvik run main.ts a "b c"
```

`--expect-code N` prints `PASS` or `FAIL` and fails the helper on a mismatch. A drive can run any program, such as a
compiled executable. The recipe of each feature is in [features/](features/README.md).

## Evidence

Each drive keeps `command.txt`, `stdout.txt`, `stderr.txt`, `exit-code.txt`, and `files-written.txt` in
`target/verify-kvik/<run>/<case>/<step>/`; `run.txt` names the binary and the commit. Check a side effect with a
second drive that reads it back. When you finish, report what you ran, with the exit code and output of each command,
and what you did not run.

## Cleanup

`$V cleanup` removes the scratch folders of the run; the evidence stays.
