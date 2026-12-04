# Exit codes and faults

A program ends with its `exitCode` (0 by default), at once with `exit(code)`, or with code 1 at its first fault: an
uncaught throw or an unhandled rejection, whose name, message, and stack go to stderr. A top-level await that never
settles ends with code 1 and a line from kvik. An error of kvik itself is one line `kvik: <text>` with code 1, and a bad
command line gives the usage with code 2, as in Deno.

## Sub-features

- `exit-code` ends with the value of `process.exitCode` at the normal end.
- `exit-now` ends at once with `exit(code)`; a pending timer does not run.
- `exit-throw` ends with code 1 and the error and its stack on stderr for an uncaught throw.
- `exit-rejection` does the same for an unhandled rejection.
- `exit-await` ends with code 1 and `kvik: the top-level await of <file> never settled`.
- `exit-usage` ends with code 2 and the usage for an unknown command.
- `exit-checks` refuses a bad exit code with a `TypeError` or a `RangeError`.

## How to get to it (user POV)

- `import process from "kvik:process"; process.exitCode = 3;`
- `import { exit } from "kvik:process"; exit(4);`
- A `throw`, a rejected promise with no handler, or `await new Promise(() => {})` at the top level.
- `kvik bogus` in a terminal.

## Driving it with verify-kvik

Preconditions:

- Baseline of the map.

- **exitCode.** `W=$($V workdir exit)`, then
  `printf 'import process from "kvik:process";\nprocess.exitCode = 3;\n' >"$W/code.ts"` and
  `$V drive exit --expect-code 3 -- kvik run code.ts`. stdout and stderr are empty.
- **exit() now.** `printf 'import { exit } from "kvik:process";\nsetTimeout(() => console.log("never"), 50);\nexit(4);\n' >"$W/now.ts"`
  and `$V drive exit --expect-code 4 -- kvik run now.ts`. stdout is empty: the timer did not run.
- **Uncaught throw.** `echo 'throw new Error("boom");' >"$W/throw.ts"` and
  `$V drive exit --expect-code 1 -- kvik run throw.ts`. stderr starts with `Error: boom` and the next line is
  `    at <anonymous> (<folder>/throw.ts:1:11)`.
- **Unhandled rejection.** `echo 'Promise.reject(new TypeError("late"));' >"$W/reject.ts"` and
  `$V drive exit --expect-code 1 -- kvik run reject.ts`. stderr starts with `TypeError: late`.
- **Await that never settles.** `echo 'await new Promise(() => {});' >"$W/await.ts"` and
  `$V drive exit --expect-code 1 -- kvik run await.ts`. stderr is
  `kvik: the top-level await of await.ts never settled`.
- **Bad exit code.** `printf 'import { exit } from "kvik:process";\nexit(1.5);\n' >"$W/bad.ts"` and
  `$V drive exit --expect-code 1 -- kvik run bad.ts`. stderr starts with
  `RangeError: Exit code must be an integer from -2147483648 to 2147483647, got: 1.5`.
- **Bad command line.** `$V drive exit --expect-code 2 -- kvik bogus`. stderr starts with
  `kvik: no command has the name bogus`, then the usage.

## Gotchas

- `exit()` does not wait for pending work, so output of a timer or of a promise after it never comes. That is the
  behavior to prove, not a flake.
- A fault ends the program at once: code after the fault in the same file never runs, so test one fault per file.
