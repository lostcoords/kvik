# kvik verification map

One file for each feature of the `kvik` binary that a user meets. The spec of the behavior is `docs/cli.md`. Start each
recipe after `$V build`, `$V doctor`, and `$V new-run` (see ../SKILL.md).

- [kvik <file>](./run.md): arguments, output streams, TypeScript, `import.meta.main`.
- [Exit codes and faults](./exit-codes.md): `exitCode`, `exit()`, an uncaught throw, a top-level await that never
  settles.
- [Files (node:fs)](./fs.md): write, read, list, rename, stat, remove, the errors of Node, the same output as Node.
- [Child processes (node:child_process)](./process.md): output, environment, exit status, a missing program.
- [fetch](./fetch.md): a local server and HTTPS.
- [kvik test](./test.md): the report, a failure, `--filter`.
- [kvik compile](./compile.md): one executable that runs from memory, its signature, `--include`.
- [The JIT](./jit.md): the same output with `--jitless`, a compiled function, `--jit-report`, the checks of a JIT change.
