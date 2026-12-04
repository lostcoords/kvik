# Processes (kvik:process)

`kvik:process` runs other programs with the `Command` of Deno: `output()` waits and gives the exit code, `success`,
stdout, and stderr. A command gets the environment of kvik plus its `env`, and a missing program rejects with
`NotFound`.

## Sub-features

- `process-output` gives stdout, stderr, the exit code, and `success` of a finished program.
- `process-env` passes `env` to the program; `env.get` reads a variable of kvik.
- `process-missing` rejects a program that does not exist with `NotFound`.

## How to get to it (user POV)

- `import { Command, env } from "kvik:process";` in a program run by `kvik run`.

## Driving it with verify-kvik

Preconditions: none beyond the map.

- **Output, environment, status, missing program.**
  ```sh
  W=$($V workdir process)
  cat >"$W/run.ts" <<'EOF'
  import { Command, env } from "kvik:process";
  const decoder = new TextDecoder();
  const out = await new Command("/bin/sh", { args: ["-c", "echo $GREETING; echo oops >&2; exit 7"], env: { GREETING: "hi" } }).output();
  console.log(JSON.stringify(decoder.decode(out.stdout)), JSON.stringify(decoder.decode(out.stderr)), out.code, out.success);
  console.log(env.get("HOME") !== undefined);
  try { await new Command("no-such-program").output(); } catch (error) { console.log((error as Error).name); }
  EOF
  $V drive process --expect-code 0 -- kvik run run.ts
  ```
  stdout is `"hi\n" "oops\n" 7 false`, then `true`, then `NotFound`.

## Gotchas

- None known.
