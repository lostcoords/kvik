# Files (kvik:fs)

`kvik:fs` gives a program the files of the machine with the names of Deno: `writeTextFile`, `readTextFile`, `mkdir`,
`readDir`, `rename`, `stat`, `remove`, and more. A failure is an error of a class of `kvik:errors`, such as `NotFound`
with the code `ENOENT`.

## Sub-features

- `fs-files` makes folders, writes, renames, lists, stats, reads, and removes.
- `fs-not-found` rejects a read of a missing file with `NotFound` and code `ENOENT`.

## How to get to it (user POV)

- `import { readTextFile, writeTextFile } from "kvik:fs";` in a program run by `kvik run`.

## Driving it with verify-kvik

Preconditions: none beyond the map.

- **Files and NotFound.**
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
- **Read the file back.** `$V drive fs --expect-code 0 -- cat data/b.txt` prints `alpha`.

## Gotchas

- None known.
