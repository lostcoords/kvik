# Child processes (node:child_process)

`node:child_process` runs other programs as Node does: `execFile` gives stdout and stderr, and an exit code that is not
0 rejects with an error that holds `code`. A child gets `process.env` unless the call gives `env`, and a missing
program fails with `ENOENT`.

## Sub-features

- `process-output` gives stdout, stderr, and the exit code of a finished program.
- `process-env` passes `env` to the program; `process.env` reads a variable of kvik.
- `process-missing` fails a program that does not exist with `ENOENT`.

## How to get to it (user POV)

- `import { execFile } from "node:child_process";` in a program run by `kvik run`.

## Driving it with verify-kvik

Preconditions: none beyond the map.

- **Output, environment, status, missing program.**
  ```sh
  W=$($V workdir process)
  cat >"$W/run.ts" <<'EOF'
  import { execFile } from "node:child_process";
  import { promisify } from "node:util";
  const run = promisify(execFile);
  try {
    await run("/bin/sh", ["-c", "echo $GREETING; echo oops >&2; exit 7"], { env: { GREETING: "hi" } });
  } catch (error) {
    console.log(JSON.stringify(error.stdout), JSON.stringify(error.stderr), error.code);
  }
  console.log(process.env.HOME !== undefined);
  try { await run("no-such-program"); } catch (error) { console.log(error.code); }
  EOF
  $V drive process --expect-code 0 -- kvik run run.ts
  ```
  stdout is `"hi\n" "oops\n" 7`, then `true`, then `ENOENT`.

## Gotchas

- No `fork` and no IPC channel yet.
