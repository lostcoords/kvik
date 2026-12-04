# kvik verification map

This folder is the maintained source for verifying what a user of the `kvik` binary sees. Read this index first, then
use the matching feature file as the recipe. The spec of the behavior is `docs/cli.md`; when the map and the spec
disagree, the binary is the truth to report, and the disagreement is a finding.

## Baseline preconditions

- Run every command from the repository root, with `V=.agents/skills/verify-kvik/scripts/verify-kvik`.
- `$V build` ran, and `$V doctor` prints no `FAIL`.
- `$V new-run` started the current run. Each feature uses its own case names, so its folders and caches stay apart.
- Never drive a server or a folder that this run did not make.

## Driving conventions

- Write each program into `$($V workdir <case>)` with a heredoc, then `$V drive <case> --expect-code N -- <command>`.
- Treat every command and program text as literal. Keep the quotes and the flags.
- A program that a feature gives reads and writes only relative paths, so it stays in its scratch folder.
- Check a side effect with a second drive that reads it back (a file, the output of a compiled program).
- `$V cleanup` at the end, also after a failed run. The evidence stays.

## Proof and skip reporting

- A proof names the feature file, the sub-feature IDs, and the evidence folder of each drive.
- CLI proof is the command, stdout, stderr, the exit code, and the files written (the helper records each one).
- Prove the failure path of a feature as well as its success path.
- Report an entry point that you could not drive with the command you tried and the unmet precondition (no network, no
  python3, not macOS). Never report it as verified through another entry point.

## Feature entry contract

Each feature file starts with an H1 and one paragraph on the behavior a user sees, then exactly four H2 sections in
this order: `Sub-features` (short IDs, one line each), `How to get to it (user POV)` (every entry point),
`Driving it with verify-kvik` (starts with `Preconditions:`, then labeled bullets that pair a user action with an exact
command and its observable result), and `Gotchas`. Keep implementation details out: only user paths, commands,
required state, and observable proof.

## Features

- [kvik run](./run.md): run a `.ts` or `.js` file with arguments, output streams, TypeScript, and `import.meta.main`.
- [Exit codes and faults](./exit-codes.md): `exitCode`, `exit()`, an uncaught throw, an unhandled rejection, a
  top-level await that never settles, and the errors of kvik itself.
- [Files (kvik:fs)](./fs.md): write, read, list, rename, stat, and remove, and the `NotFound` error.
- [Processes (kvik:process)](./process.md): `Command` output, environment, exit status, and a missing program.
- [fetch](./fetch.md): a local server, HTTPS, and a refused connection.
- [kvik test](./test.md): the report, a failure, `--filter`, steps, and no test files.
- [kvik compile](./compile.md): one executable that runs from memory, its arguments, its name, and its signature.
