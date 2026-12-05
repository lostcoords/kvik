# Files (node:fs)

`node:fs` and `node:fs/promises` give a program the files of the machine with the API of Node: the sync forms
(`readFileSync`, `writeFileSync`, `mkdirSync`, `readdirSync`, `statSync`, `rmSync`, …), the callback forms, the promise
forms, and file descriptors (`openSync`, `readSync`, `writeSync`). A bare `fs` is `node:fs`. A failure is an `Error` of
Node: `ENOENT: no such file or directory, open 'x'`, with `errno`, `code`, `syscall`, and `path`.

## Sub-features

- `fs-files` makes folders, writes, renames, lists, stats, reads, and removes.
- `fs-not-found` throws for a read of a missing file the error of Node with code `ENOENT`.
- `fs-same-as-node` prints the same output as Node for one script.

## How to get to it (user POV)

- `import fs from "node:fs";` or `import { readFile } from "node:fs/promises";` in a program run by `kvik run`.

## Driving it with verify-kvik

Preconditions: none beyond the map. `node` is on PATH for `fs-same-as-node`.

- **Files and ENOENT.**
  ```sh
  W=$($V workdir fs)
  cat >"$W/files.js" <<'EOF'
  import fs from "node:fs";
  import { readFile } from "node:fs/promises";
  fs.mkdirSync("data/nested", { recursive: true });
  fs.writeFileSync("data/nested/a.txt", "alpha");
  fs.renameSync("data/nested/a.txt", "data/b.txt");
  const names = fs.readdirSync("data", { withFileTypes: true }).map((entry) => entry.name + (entry.isDirectory() ? "/" : ""));
  console.log(names.join(" "), fs.statSync("data/b.txt").size, await readFile("data/b.txt", "utf8"));
  try { fs.readFileSync("data/missing.txt"); } catch (error) { console.log(error.code, error.syscall, error.message); }
  fs.rmSync("data/nested", { recursive: true });
  EOF
  $V drive fs --expect-code 0 -- kvik run files.js
  ```
  stdout is `b.txt nested/ 5 alpha` then `ENOENT open ENOENT: no such file or directory, open 'data/missing.txt'`;
  files written is `./data/b.txt`.
- **Same as Node.** Run the same script with `node` in a fresh workdir (copy it as `files.mjs`) and diff the two
  stdouts: they are equal.
- **Read the file back.** `$V drive fs --expect-code 0 -- cat data/b.txt` prints `alpha`.

## Gotchas

- kvik loads only `.js` and `.ts` files: give Node a `.mjs` copy of an ES module.
- The streams (`createReadStream`, `createWriteStream`) and `watch` are missing.
