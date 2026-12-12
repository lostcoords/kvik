# The kvik CLI

`kvik` is a JavaScript and TypeScript runtime for command-line programs. Its system API is Node: use `node:*`
modules and Node globals. The `kvik:*` namespace keeps only APIs that Node does not provide; the public module in that
namespace is `kvik:tui`.

The commands in this document describe the `kvik` binary. The Linux binaries need glibc 2.28 or newer.

## Scope

- `kvik <file>` runs one JavaScript or TypeScript file.
- `kvik test` runs `node:test` files (see its placeholder section below).
- `kvik compile` writes one executable containing a program and its modules.

## Commands

```text
kvik [--jitless] [--jit-report] <file> [arguments...]
kvik test [--jitless] [flags] [patterns...]
kvik compile [--output <path>] [--include <path>]... [--target <name> | --target-binary <path>] <file>
kvik --version
kvik --help
```

- `<file>` is a `.js`, `.mjs`, `.cjs`, `.ts`, or `.mts` file. A path is relative to the current folder.
- `kvik <file>` gives every argument after `<file>` to the program unchanged. A flag of `kvik` comes before `<file>`, and
  `process.execArgv` holds them, as it holds the flags of `node`. `--` ends the flags, so the file can start with `-`.
- A first argument `test` or `compile` is a command; anything else is the file, as in `node <file>`. There is no
  `run` command: `spawn(process.execPath, [...process.execArgv, file])` runs a file, as it does with Node.
- `kvik compile` writes one executable. `--output` (`-o`) names it; an output ending in `/` is a folder for it.
- `--include <path>` adds a module that no static import reaches. It can repeat.
- A compiled program gives every argument to the program. It has no `kvik` subcommands or flags.

## `kvik <file>`

`kvik <file> [arguments...]` runs a program much like `node <file>`. The runtime supplies the Node globals and
`node:*` modules. `process.argv` contains the path of `kvik`, the absolute path of `<file>`, and the arguments after
`<file>`. A compiled program instead receives all arguments given to its executable.

`console.log`, `console.info`, and `console.debug` write to stdout. `console.warn` and `console.error` write to
stderr. A program that imports no `kvik:tui` does not touch the terminal.

### The JIT

Hot functions of a numeric subset run as machine code, from their second call. The subset, and the rules of when
and how much it compiles, are in the comment at the top of `crates/kvik-engine-sys/jit/compile.c`. In short:

- A function compiles at its second call, unless it has no loop and fewer than 4 operations. A hot loop of code that
  runs in the interpreter, such as the top level of a module, compiles by itself.
- Compiled code checks the kinds of its values at each call. Code whose checks keep failing, or that keeps leaving
  for the interpreter before its loops did much work, is dropped. After a phase in which it mostly held, the function
  compiles again for its new calls; else it tries again at its 64th and 1024th call, and code that mostly left stays
  in the interpreter.
- Inlining, the size of one function, and the size of all compiled code have limits; past them, code stays in the
  interpreter.

- `--jitless` runs every function in the interpreter, as `node --jitless` does.
- `--jit-report` prints a report to stderr at exit: the share of samples in compiled code, in the interpreter, and in
  native code, then the 20 functions with the most samples in the interpreter, each with the last decision of the JIT
  about it, such as `not compiled: a generator or an async function`. A function with no name in the source, such as a
  method or an arrow function in a field, shows the name that its field gives it. A sample is taken about every 10000
  calls and loop iterations, so the report counts work, not time (a C function such as a regular expression is not in
  it), and is the same at each run of a program. The entry of a function that native code calls, such as a callback of
  `map`, counts as native code. A second line counts the compiles: tried, compiled, dropped, their time, and the most
  machine code held at once.

### Exit codes

- A normal end uses `process.exitCode`, or 0 when it is `undefined`.
- `process.exit(code)` ends the program immediately with `code`, or with `process.exitCode` when no code is given.
- An uncaught throw or an unhandled rejection ends `kvik <file>` with code 1. The error name, message, and stack go to
  stderr. The first fault ends the program.
- If an `uncaughtException` handler throws, the program ends with code 7 and does not emit another `exit` event.
- A top-level `await` that never settles ends the program with code 13, as it does with Node. `kvik` writes
  `kvik: the top-level await of <file> never settled` when `process.exitCode` is still 0. A code already set by the
  program is kept and produces no warning.
- An error from `kvik` itself, such as a missing file, is one line on stderr in the form `kvik: <text>` and has code
  1.
- A bad command line writes the usage on stderr and has code 2.

These exit rules match the corresponding behavior of `node <file>`, including `process.exitCode` and the code 13 for
an unsettled top-level await.

### When a program ends

A program ends when its main module has run and the event loop has no work that keeps it alive. The following work keeps
the loop alive:

- a timer that has not fired, or an interval that is not cleared;
- a native operation that has not settled, such as a read, a write, a `fetch`, or the wait for a child program;
- a listening server of `node:net`, and a read of an open socket;
- an open `Terminal` of `kvik:tui`, until `terminal.close()`.

The loop also runs each pending QuickJS job, such as a promise reaction, before it ends. A pending promise with no
other work does not keep the loop alive. A timer, an immediate, and a child of `node:child_process` keep the loop alive
until they end; `unref()` lets the program end first.

The event loop counts referenced timers, pending native operations, and holds for sockets, child programs, and
terminals. It runs timers, posted work, immediates, and close callbacks, then ticks and promise jobs after each
callback. It ends when the count is zero and no work waits.

### The JavaScript API

A program reads its arguments and sets its exit code through the global `process`, which `node:process` exports too.

| Name | Shape |
| --- | --- |
| `process.argv` | `kvik` path, file path, then program args; a compiled program gets executable args. |
| `process.exit(code?)` | End after the `exit` event; the default code is `process.exitCode`. |
| `process.exitCode` | Normal-end code; default `undefined` (0). |
| `import.meta.main` | `true` in the module that `kvik <file>` starts; imported modules have `false`. |

An integer or numeric text sets `process.exitCode`. Another value throws `ERR_INVALID_ARG_TYPE`; a fraction throws
`ERR_OUT_OF_RANGE`.

`import.meta.url`, `import.meta.filename`, and `import.meta.dirname` exist for a file module. They identify that file,
its absolute file name, and its containing directory. A built-in module has only its `kvik:` URL and
`import.meta.main === false`.

## Import attributes

An import with `type: "json"` or `type: "text"` reads a file that is not a module. The `with` attribute syntax
follows Node; `type: "text"` is a kvik extension:

```ts
import { version } from "../package.json" with { type: "json" };
import pkg from "../package.json" with { type: "json" };
import text from "../skills/vostro/SKILL.md" with { type: "text" };
const again = await import("../package.json", { with: { type: "json" } });
```

- `type: "json"` takes a `.json` file. The default export is the parsed JSON. Kvik also provides each key of a JSON
  object as a named export.
- `type: "text"` takes any file. The default export is its text.
- One file with two types is two modules. An import of the same file and type gives the same module.
- The errors use Node error names and codes: `ERR_IMPORT_ATTRIBUTE_MISSING` for a `.json` file without
  `type: "json"`, `ERR_IMPORT_ATTRIBUTE_UNSUPPORTED` for another type or key, and
  `ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE` for an incompatible file or built-in module. A non-JSON file with
  `type: "json"` throws a `SyntaxError` whose message starts with its path.
- The types declare `.md` and `.txt` imports as `string`. For a `.json` import, set `resolveJsonModule` in
  `tsconfig.json`.

## The terminal interface

- `await Terminal.open(options)` opens the terminal: raw mode, the alternate screen, and the input reader.
  `terminal.close(text)` restores the terminal, then writes `text` to stdout. A fault, `exit`, an ending signal, and a
  panic also restore it.
- stdin and stdout must be terminals. Otherwise `Terminal.open` rejects and the program can catch the rejection.
- `console` writes while the terminal is open break the screen.

## `kvik test`

`kvik test [flags] [patterns...]` runs the `node:test` files of a project as `node --test` does.

- **Files.** Without a pattern, the files of the current folder that match the default pattern of Node 26,
  `**/{test,test/**/*,test-*,*[._-]test}.{js,mjs,cjs,ts,mts,cts}`. A pattern is a glob relative to the current
  folder; a folder searches the default pattern inside it. `node_modules` and hidden folders stay out. A named file
  that does not exist ends with `Could not find '<pattern>'` and code 1.
- **Isolation.** Each file runs in its own `kvik <file>`, with `NODE_TEST_CONTEXT=child`, at most
  `--test-concurrency` at once (by default one less than the cores). The report keeps the order of the files.
- **Report.** The `spec` reporter of Node: a line for each test, `▶` for a suite, the summary (`tests`, `suites`,
  `pass`, `fail`, `cancelled`, `skipped`, `todo`, `duration_ms`), and the failing tests with their place and error.
  A file that reports no test, or that fails outside of its tests, is a test named by its path.
- **Flags.** `--test-name-pattern`, `--test-skip-pattern` (each can repeat; `/source/flags` or the source of a
  pattern), `--test-only`, `--test-concurrency <n>`, `--test-timeout <ms>`, and `--test-reporter spec`. `--jitless`
  runs each file with `kvik --jitless`. Another flag is a bad command line, with code 2.
- **Exit codes.** 1 when a test fails or is cancelled, else 0.

A test file also runs alone, as `kvik file.test.ts`, which prints the same report for that file and sets the exit
code, as `node file.test.ts` does. In a file that runs alone, `only` filters without `--test-only`, as in Node.

`node:test` has `test`/`it`, `describe`/`suite` with `skip`, `todo`, and `only`, the hooks `before`, `after`,
`beforeEach`, and `afterEach`, and a context with `name`, `fullName`, `filePath`, `signal`, `diagnostic`, `skip`,
`todo`, `plan`, `assert`, `runOnly`, `test`, and the hooks. Not yet: `mock`, snapshots, `run()`, coverage, watch,
shards, and the `tap`, `dot`, and `junit` reporters. A test that a running test registers after an `await`, without
`t.test`, belongs to the file and not to that test: the engine keeps no async context across `await` (KVIK-44).

## `kvik compile`

`kvik compile` has no Node counterpart for its default output name.

1. Start at `<file>` and at each `--include`, and follow the graph with the resolver of `kvik <file>`: each static
   `import` and `export ... from`, each `import()` of a string literal, and each `require()` of a string literal.
   Packages resolve from `node_modules` with their `exports` and `imports` conditions, self references, and linked
   (symlinked) packages, which keep their real paths and nested dependency versions. `.js`, `.mjs`, `.cjs`, `.ts`,
   and `.mts` files go in; a CommonJS file keeps its script semantics (sloppy mode, a hashbang) and its `require`
   cache, cycles, and `require.main`. The package manifests, JSON files, and the files of imports with attributes
   travel as text.
2. Strip each `.ts` and `.mts` file and compile each ES module to QuickJS bytecode. A module with an import with attributes goes
   in as JavaScript and compiles at the start, because QuickJS-NG bytecode drops import attributes; a CommonJS file
   goes in as its source. A `require()` that a `try` guards, an `import()` that is caught, and a native addon keep the error that they give at run time instead of stopping the compile; native addons do not run. A static import of a `.json` file without `type: "json"` stops the compile; a dynamic one keeps its run-time error `ERR_IMPORT_ATTRIBUTE_MISSING`.
3. Copy the running `kvik` binary, or the one of `--target` or `--target-binary`, to the output and add the bytecode
   and a trailer to it.

`--target <name>` cross-compiles for `linux-x64`, `linux-arm64`, `darwin-x64`, or `darwin-arm64`, as Bun's `--target`
does. It downloads the binary `kvik-<rust target>` of the GitHub release of the running version, checks it against
the `SHA256SUMS` of that release, and keeps it in `kvik/targets/v<version>` of an absolute `$XDG_CACHE_HOME`, else of
`~/.cache`, so a later compile needs no network. It follows the redirects of GitHub, but not one from `https` to `http`.
The program compiles first, so a fault in it costs no download. A development build (a version with `-dev`) has no
release, and stops with an error that names `--target-binary`. `KVIK_RELEASES` replaces the base URL
`https://github.com/lostcoords/kvik/releases/download`, for a mirror; a mirror keeps its downloads in a folder of its
own.

`--target-binary <path>` cross-compiles: the program runs on the platform of that binary, such as the macOS arm64
`kvik` on a Linux host. The bytecode does not depend on the platform, so the target binary needs only the engine
stamp of the running `kvik` (see below): a binary without it, or with another one, stops the compile. A macOS target
gets its signature as on macOS.

The default output name is the input file name without its extension. For example, compiling `main.ts` inside the
folder `app` writes `app`. The names `mod`, `index`, and `cli` also use their containing folder name. A version after
`@` is removed when it does not start the name. `--output` replaces this name; an output ending in `/` places the
inferred executable in that folder.

A missing parent folder is created. A folder or an existing file that is not a compiled program stops the compile. The
new executable is written next to the output as `.<name>.kvik-partial` and renamed over it, so a failed compile keeps an
old compiled program and leaves no partial file. The line `Compile <file> to <output>` goes to stderr.

The payload holds the entry, each module (its path below the folder of the program, and its bytecode, its JavaScript,
or its CommonJS source), the texts (JSON, typed imports, and package manifests), and an alias for each absolute path
that a source imports and each linked package. A module name is its path below `/kvik-program`, so imports resolve
among the modules with the same resolver as `kvik <file>`. A stack names the source file in the program, for example
`at f (/kvik-program/lib/x.ts:3:5)`. `kvik_core::Program` holds the payload.

The trailer holds the engine stamp, its length, the payload length as a little-endian `u64`, and the magic text
`KVIKPROG`. A start of `kvik` reads the end of its own file (on macOS, the bytes before the code signature). When it
finds the trailer, it runs the payload with each argument and reads no module file.

QuickJS bytecode needs the exact engine build. The stamp, `kvik engine <hash> layout <n>`, holds a hash of what
decides the bytecode format (the QuickJS-NG sources with the patches of kvik, and the byte order and pointer width of
the target) and the layout of the payload. A wrong stamp stops the start with an error. Each kvik binary carries its
stamp in its data, after the text `KVIKSTAMP:`, and `kvik compile` refuses a binary without it or with another one.
The bytecode keeps debug data for stack lines and drops the source.

A module whose name the program computes at run time is not in the payload unless `--include` names it. Such an `import()` throws an error that names the file and says to give it to `kvik compile` with `--include`; such a `require()` throws the `MODULE_NOT_FOUND` error of Node, with its `requireStack`. A file that the program reads with `node:fs`, such as an asset, stays on disk: the payload holds only
modules and the texts above. The built-in modules, `node:*` and `kvik:*`, are already in the binary, so the payload holds only the
program's files.

A compiled module keeps its path relative to the deepest folder that holds each module of the program. Its
`import.meta.url`, `filename`, and `dirname` are that path below the folder of the executable, and an import of such a
path finds the module in the program. The compiled entry has `import.meta.main === true`.

On macOS, the output has an ad-hoc signature, and `codesign --verify --strict` passes. The compiled program uses the
same exit behavior as `kvik <file>`.

## The Rust API changes

| Change | Current use |
| --- | --- |
| `Runtime::wait_for_idle(...)` | `kvik <file>` waits for an idle engine. |
| The timer future ends when no timer is left | The event loop can become idle. |
| `Runtime::import_main(path)` | The CLI marks the entry with `import.meta.main`. |
| `kvik_process::set_args`, `set_exit_function`, `exit_code` | Host supplies args, exit handling, and final code. |
| A module table supplied at start | A compiled program loads its files from memory. |
| `kvik_tui::install(&runtime, Terminal)` | `Auto` opens the terminal; yuke gives `Host`. |

## Current decisions

- Compiled programs on macOS use an ad-hoc signature, made without `codesign`, so any host can make it. `kvik compile`
  cuts the copied binary at its code signature, appends the payload, grows `__LINKEDIT`, and writes a new signature as
  the linker does: one CodeDirectory with the flags adhoc and linker-signed, a SHA-256 hash of each 4 KiB page, and
  the output file name as its identifier. A binary without a signature, such as an x86_64 build, gives an unsigned
  output. A universal binary stops the compile. To ship a program, sign it again with `codesign` and your identity; a
  notarized program needs the `com.apple.security.cs.allow-jit` entitlement for the JIT.
- `kvik <file>` ends at the first uncaught fault with code 1. A host can choose another response through
  `set_fault_function`.
