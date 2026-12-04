# Files (kvik:fs)

`kvik:fs` gives a program the files of the machine with the names of Deno: `writeTextFile`, `readTextFile`,
`writeFile`, `readFile`, `mkdir`, `readDir`, `rename`, `stat`, `lstat`, and `remove`. A failure is an error of a class
of `kvik:errors` with the POSIX name in `code`, such as `NotFound` with `ENOENT`. A bad number option throws a
`TypeError` or a `RangeError` before any file changes.

## Sub-features

- `fs-write-read` writes a text file and reads it back.
- `fs-tree` makes nested folders, renames a file, lists a folder, and removes a folder.
- `fs-stat` gives the size and the kind of a file.
- `fs-not-found` rejects a read of a missing file with `NotFound` and code `ENOENT`.
- `fs-checks` refuses a bad `mode` with a `RangeError` and writes no file.

## How to get to it (user POV)

- `import { readTextFile, writeTextFile, ... } from "kvik:fs";` in a program run by `kvik run`.

## Driving it with verify-kvik

Preconditions:

- Baseline of the map.

- **Write, list, rename, stat, read, remove.**
  ```sh
  W=$($V workdir fs)
  cat >"$W/files.ts" <<'EOF'
  import { mkdir, readDir, readTextFile, remove, rename, stat, writeTextFile } from "kvik:fs";
  await mkdir("data/nested", { recursive: true });
  await writeTextFile("data/nested/a.txt", "alpha");
  await rename("data/nested/a.txt", "data/b.txt");
  const names: string[] = [];
  for await (const entry of readDir("data")) names.push(entry.name + (entry.isDirectory ? "/" : ""));
  console.log(names.sort().join(" "), (await stat("data/b.txt")).size, await readTextFile("data/b.txt"));
  try { await readTextFile("data/missing.txt"); } catch (error) { console.log((error as Error).name, (error as { code?: string }).code); }
  await remove("data/nested");
  EOF
  $V drive fs --expect-code 0 -- kvik run files.ts
  ```
  stdout is `b.txt nested/ 5 alpha` then `NotFound ENOENT`; files written is `./data/b.txt`.
- **Read back the side effect.** `$V drive fs --expect-code 0 -- cat data/b.txt` prints `alpha`, and
  `$V drive fs --expect-code 1 -- ls data/nested` fails: the folder is gone.
- **Bad mode.** `printf 'import { writeTextFile } from "kvik:fs";\nawait writeTextFile("m.txt", "x", { mode: 1.5 });\n' >"$W/mode.ts"`
  and `$V drive fs --expect-code 1 -- kvik run mode.ts`. stderr starts with
  `RangeError: The option mode must be an integer from 0 to 4095, got: 1.5`, and files written is empty.

## Gotchas

- `readDir` gives the entries in the order of the file system; sort them before you compare.
- Relative paths start in the scratch folder, because the helper runs each drive there.
