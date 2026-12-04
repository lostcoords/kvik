# Exit codes and faults

A program ends with its `exitCode` (0 by default), at once with `exit(code)`, or with code 1 at its first fault (an
uncaught throw or an unhandled rejection), whose name, message, and stack go to stderr. A top-level await that never
settles ends with code 1 and a line from kvik.

## Sub-features

- `exit-code` ends with the value of `process.exitCode` at the normal end.
- `exit-now` ends at once with `exit(code)`; a pending timer does not run.
- `exit-throw` ends with code 1 and the error on stderr for an uncaught throw.
- `exit-await` ends with code 1 for a top-level await that never settles.

## How to get to it (user POV)

- `process.exitCode = 3`, `exit(4)`, a `throw`, or a top-level `await` that never settles, in a program run by
  `kvik run`.

## Driving it with verify-kvik

Preconditions: none beyond the map. First `W=$($V workdir exit)`.

- **exitCode.** `printf 'import process from "kvik:process";\nprocess.exitCode = 3;\n' >"$W/code.ts"`, then
  `$V drive exit --expect-code 3 -- kvik run code.ts`. stdout and stderr are empty.
- **exit() now.** `printf 'import { exit } from "kvik:process";\nsetTimeout(() => console.log("never"), 50);\nexit(4);\n' >"$W/now.ts"`,
  then `$V drive exit --expect-code 4 -- kvik run now.ts`. stdout is empty.
- **Uncaught throw.** `echo 'throw new Error("boom");' >"$W/throw.ts"`, then
  `$V drive exit --expect-code 1 -- kvik run throw.ts`. stderr starts with `Error: boom`.
- **Await that never settles.** `echo 'await new Promise(() => {});' >"$W/await.ts"`, then
  `$V drive exit --expect-code 1 -- kvik run await.ts`. stderr is
  `kvik: the top-level await of await.ts never settled`.

## Gotchas

- `exit()` does not wait for timers; the missing `never` is the behavior to prove.
