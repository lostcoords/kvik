# kvik compile

`kvik compile [--output <path>] [--include <path>]... <file>` writes one executable that runs the program, as
`deno compile` does. The executable runs from memory: it still works after it moves and its sources are gone. It
gives each of its arguments to the program, has no flags of kvik, and on macOS has a valid ad-hoc signature. Its
default name is the name that Deno infers: `main.ts` in folder `app` gives `app`.

## Sub-features

- `compile-run` writes an executable that runs the program with each of its arguments, flags included.
- `compile-memory` keeps working after the executable moves and the sources are removed.
- `compile-name` names the executable as Deno does when there is no `--output`.
- `compile-include` adds a module for a dynamic import that no static import reaches.
- `compile-missing` throws for a module out of the program, naming `--include`.
- `compile-signature` passes `codesign --verify --strict` on macOS.
- `compile-keep` refuses to overwrite a file that is not a compiled program.

## How to get to it (user POV)

- `kvik compile main.ts`, `kvik compile -o tool main.ts`, `kvik compile --include lib/late.ts main.ts`, then run the
  executable.

## Driving it with verify-kvik

Preconditions:

- Baseline of the map. macOS for `compile-signature`.

- **Compile with the default name.**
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
  `$V drive compile --expect-code 0 -- sh -c 'mkdir -p bin && mv app/app bin/app && rm -rf app && bin/app run --help "a b"'`.
  stdout is `hello late ["run","--help","a b"] true`.
- **Signature (macOS).** `$V drive compile --expect-code 0 -- codesign --verify --strict bin/app`: empty output.
- **Module out of the program.**
  `printf "const name = 'other.ts';\nawait import('./' + name);\n" >"$W/dyn.ts"`, `echo 'console.log(1);' >"$W/other.ts"`,
  `$V drive compile --expect-code 0 -- kvik compile -o dyn dyn.ts`, then `$V drive compile --expect-code 1 -- ./dyn`.
  stderr starts with
  `TypeError: the compiled program has no module /kvik-program/other.ts: give it to kvik compile with --include`.
- **Keep a file.** `echo keep >"$W/notes.txt"` and `$V drive compile --expect-code 1 -- kvik compile -o notes.txt dyn.ts`.
  stderr starts with `kvik: cannot compile to notes.txt because the file exists and is no compiled program`, and
  `$V drive compile -- cat notes.txt` still prints `keep`.

## Gotchas

- A stack of a compiled program names `/kvik-program/<path>`, not the folder of the compile.
- An executable is about 7 MB in release and 36 MB in debug; the copy of `written/` keeps only files up to 1 MB, so the
  evidence of an executable is its line in `files-written.txt`.
- A program of another kvik build stops with `the program was compiled by ...: compile it again`; rebuild and compile
  again after `$V build`.
