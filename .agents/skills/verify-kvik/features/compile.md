# kvik compile

`kvik compile [--output <path>] [--include <path>]... <file>` writes one executable that runs the program, as
`deno compile` does. The executable runs from memory, so it still works after it moves and its sources are gone, and it
gives each of its arguments to the program. Its default name is the one Deno infers: `main.ts` in folder `app` gives
`app`.

## Sub-features

- `compile-run` writes an executable that runs the program with each of its arguments, flags included.
- `compile-memory` keeps working after the executable moves and the sources are removed.
- `compile-include` adds a module for a dynamic import that no static import reaches.
- `compile-missing` throws for a module out of the program, and names `--include`.
- `compile-signature` passes `codesign --verify --strict` on macOS (an invalid signature still runs, so only this
  check proves it).

## How to get to it (user POV)

- `kvik compile main.ts`, then run the executable.

## Driving it with verify-kvik

Preconditions: macOS for `compile-signature`.

- **Compile.**
  ```sh
  W=$($V workdir compile)
  mkdir -p "$W/app/lib"
  cat >"$W/app/main.ts" <<'EOF'
  import { args } from "kvik:process";
  import { greet } from "./lib/greet.ts";
  const late = await import(import.meta.dirname + "/lib/late.ts");
  console.log(greet(late.name), JSON.stringify(args), import.meta.main);
  EOF
  echo 'export const greet = (name: string): string => `hello ${name}`;' >"$W/app/lib/greet.ts"
  echo 'export const name: string = "late";' >"$W/app/lib/late.ts"
  $V drive compile --expect-code 0 -- sh -c 'cd app && kvik compile --include lib/late.ts main.ts'
  ```
  stderr is `Compile main.ts to app`; files written has `./app/app`.
- **Run from memory after the sources are gone.**
  `$V drive compile --expect-code 0 -- sh -c 'mkdir -p bin && mv app/app bin/app && rm -rf app && bin/app run --help "a b"'`:
  stdout is `hello late ["run","--help","a b"] true`.
- **Signature (macOS).** `$V drive compile --expect-code 0 -- codesign --verify --strict bin/app`: empty output.
- **Module out of the program.**
  `printf "const name = 'other.ts';\nawait import('./' + name);\n" >"$W/dyn.ts"` and `echo 'console.log(1);' >"$W/other.ts"`,
  then `$V drive compile --expect-code 0 -- kvik compile -o dyn dyn.ts` and `$V drive compile --expect-code 1 -- ./dyn`:
  stderr starts with
  `TypeError: the compiled program has no module /kvik-program/other.ts: give it to kvik compile with --include`.

## Gotchas

- After `$V build`, compile again: a program of another kvik build stops with `compile it again`.
