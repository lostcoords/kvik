# Processes (kvik:process)

`kvik:process` runs other programs with the `Command` of Deno: `output()` waits and gives the exit code, `success`,
stdout, and stderr; `spawn()` gives a child with streams and a status. A command gets the environment of kvik plus its
`env`. A missing program rejects with `NotFound`. `env.get` reads a variable of kvik itself.

## Sub-features

- `process-output` gives stdout, stderr, the exit code, and `success` of a finished program.
- `process-env` passes `env` to the program on top of the environment of kvik.
- `process-missing` rejects a program that does not exist with `NotFound`.
- `process-env-get` reads a variable of the environment of kvik.
- `process-checks` refuses a wrong type in `args` with a `TypeError` from `spawn` and `output`.

## How to get to it (user POV)

- `import { Command, env } from "kvik:process";` in a program run by `kvik run`.

## Driving it with verify-kvik

Preconditions:

- Baseline of the map. `/bin/sh` exists (macOS, Linux).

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
- **Wrong type.** `printf 'import { Command } from "kvik:process";\nawait new Command("/bin/echo", { args: [1 as unknown as string] }).output();\n' >"$W/bad.ts"`
  and `$V drive process --expect-code 1 -- kvik run bad.ts`. stderr starts with
  `TypeError: The option args must be an array of strings`.

## Gotchas

- The exit code of a program that a signal ended is 128 plus the signal number, and `signal` names it.
- `new Command(...)` never throws; the checks come at `spawn()` or `output()`, as in Deno.
