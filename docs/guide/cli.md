---
title: Command line
description: Run JavaScript and TypeScript scripts and compile standalone executables with kvik.
---

# Command line

## Run a script

```sh
kvik run main.ts
kvik run main.ts first "second argument"
```

Arguments after the file name go to the program unchanged. Read them with `process.argv.slice(2)`.

Use `console.log` for stdout and `console.error` for stderr. Set `process.exitCode` to choose the exit code when the program finishes:

```ts
const name = process.argv[2];

if (!name) {
  console.error("Give a name.");
  process.exitCode = 1;
} else {
  console.log(`Hello, ${name}.`);
}
```

The program finishes when its module has run and no referenced work keeps the event loop alive. Timers, pending I/O, listening sockets, and an open TUI can keep it alive. A pending promise alone does not.

An uncaught exception or unhandled rejection ends the program with a nonzero exit code. A bad kvik command line exits with code 2.

## Compile a tool

```sh
kvik compile --output my-tool main.ts
./my-tool first "second argument"
```

`-o` is the short form of `--output`. Without an output path, kvik chooses a name from the entry file.

Compilation follows static imports and dynamic imports with a string literal. Use `--include` for a module whose path is calculated at runtime:

```sh
kvik compile --output my-tool --include ./commands/status.ts main.ts
```

Repeat `--include` for more modules. Imports from `node_modules` can be part of the compiled program too.

The executable includes the runtime and the compiled module graph. It does not need the original source files. It targets the platform of the kvik binary that creates it; cross-compilation is not available yet.

Runtime file access still reads the filesystem. If your tool reads a configuration file, that file must exist where the tool expects it. Assets imported with `type: "json"` or `type: "text"` are included in the module graph.

On macOS, kvik applies an ad-hoc code signature. It is not an Apple notarization or Developer ID signature.

## Help and version

```sh
kvik --help
kvik --version
```

## Run tests

Write tests with `node:test` and `node:assert/strict`. Save this as `paths.test.ts`, or [download the example](/examples/paths.test.ts):

<<< @/public/examples/paths.test.ts

```sh
kvik test
kvik test paths.test.ts
kvik test --test-name-pattern "relative" paths.test.ts
```

`kvik test` discovers test files and runs each file in a separate process, as `node --test` does. A failed test gives a nonzero exit code.

The runner supports Node-style hooks, suites, subtests, and the `spec` reporter. Mocks, snapshots, coverage, watch mode, and other reporters are not available yet.
