# kvik run

`kvik run <file> [arguments...]` runs a TypeScript or JavaScript program with every module of kvik. Each argument
after the file reaches the program as it is, even one that looks like a flag. `console.log` writes to stdout and
`console.error` to stderr.

## Sub-features

- `run-args` gives each argument after the file to `process.argv`, after the path of the file, flags included.
- `run-streams` sends `console.log` to stdout and `console.error` to stderr.
- `run-main` sets `import.meta.main` to `true` in the entry, `false` in an imported module.
- `run-ts` runs a TypeScript file with types and interfaces.
- `run-missing` ends with code 1 and one line from kvik for a file that does not exist.

## How to get to it (user POV)

- `kvik run main.ts a b` in a terminal.

## Driving it with verify-kvik

Preconditions: none beyond the map.

- **Arguments, streams, main, TypeScript.**
  ```sh
  W=$($V workdir run-args)
  cat >"$W/main.ts" <<'EOF'
  const args = process.argv.slice(2);
  import { imported } from "./part.ts";
  interface Shape { name: string }
  const shape: Shape = { name: "ok" };
  console.log(JSON.stringify(args), import.meta.main, imported, shape.name);
  console.error("to stderr");
  EOF
  echo 'export const imported: boolean = import.meta.main;' >"$W/part.ts"
  $V drive run-args --expect-code 0 -- kvik run main.ts a "b c" --flag
  ```
  stdout is `["a","b c","--flag"] true false ok`, stderr is `to stderr`.
- **Missing file.** `$V drive run-args --expect-code 1 -- kvik run missing.ts`: stderr is
  `kvik: cannot read missing.ts: No such file or directory (os error 2)`.

## Gotchas

- None known.
