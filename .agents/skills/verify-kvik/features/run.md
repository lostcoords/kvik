# kvik run

`kvik run <file> [arguments...]` runs a TypeScript or JavaScript program with every module of kvik. Each argument
after the file reaches the program as it is, even one that looks like a flag. `console.log` writes to stdout and
`console.error` to stderr. A TypeScript file loses its types and runs; syntax with no erasable form, such as an `enum`,
is refused before the program starts.

## Sub-features

- `run-args` gives each argument after the file to `args` of `kvik:process`, flags included.
- `run-streams` sends `console.log` to stdout and `console.error` to stderr.
- `run-main` sets `import.meta.main` to `true` in the entry, `false` in an imported module.
- `run-ts` runs a TypeScript file with types, interfaces, and `import type`.
- `run-ts-refused` refuses an `enum` with a `SyntaxError` that names the file, the line, and the column.

## How to get to it (user POV)

- `kvik run main.ts a b` in a terminal.
- `kvik run main.js` for a JavaScript file.

## Driving it with verify-kvik

Preconditions:

- Baseline of the map.

- **Arguments, streams, main.** Write the program, then run it with arguments:
  ```sh
  W=$($V workdir run)
  cat >"$W/main.ts" <<'EOF'
  import { args } from "kvik:process";
  import { imported } from "./part.ts";
  interface Shape { name: string }
  const shape: Shape = { name: "ok" };
  console.log(JSON.stringify(args), import.meta.main, imported, shape.name);
  console.error("to stderr");
  EOF
  echo 'export const imported: boolean = import.meta.main;' >"$W/part.ts"
  $V drive run --expect-code 0 -- kvik run main.ts a "b c" --flag
  ```
  stdout is `["a","b c","--flag"] true false ok`, stderr is `to stderr`, exit code `0`.
- **TypeScript refused.** Run a file with an enum:
  ```sh
  echo 'enum E { A }' >"$($V workdir run)/enum.ts"
  $V drive run --expect-code 1 -- kvik run enum.ts
  ```
  stderr is `SyntaxError: <folder>/enum.ts:1:1: an enum has no erasable form: use an object`, exit code `1`.
- **Missing file.** `$V drive run --expect-code 1 -- kvik run missing.ts`: stderr is
  `kvik: cannot read missing.ts: No such file or directory (os error 2)`.

## Gotchas

- A flag before the file is a fault of the command line (exit code `2`): `kvik run --watch main.ts`.
- The first run of a TypeScript file strips it into the cache; the case cache of the helper starts empty, so the first
  drive of a case is the cold path.
- Paths in a stack are the absolute paths of the scratch folder; compare their end, not the whole path.
