# The kvik CLI

Draft of 2026-12-04. It defines the binary `kvik` before the code exists. The plan comes from yuke-rs
`notes/kvik-api.md` and `notes/kvik-modules.md`, "The CLI".

The rule: copy Deno as much as possible, its names, its flags, and its behavior. An agent then knows the API, and
kvik stays consistent. Each change from Deno has a reason in this file.

## Scope

- The first version has `kvik run` and `kvik compile`.
- `kvik test` exists (see its section).
- `kvik types`, `kvik check`, the import map `kvik.json`, and `compile --target` come later.
- A crate `kvik-cli` holds the binary `kvik`. It turns on every feature of `kvik` and installs `kvik-tui`. It parses
  its arguments with no new dependency.

## Commands

```text
kvik run <file> [arguments...]
kvik compile [--output <path>] [--include <path>]... <file>
kvik --version
kvik --help
```

- `<file>` is a `.ts` or a `.js` file. A path is relative to the current folder.
- `kvik run` gives each argument after `<file>` to the program, as it is. A flag of kvik comes before `<file>`.
- `kvik compile` writes one executable. `--output` (`-o`) names it; an output that ends with `/` is a folder for it. The
  default is the name that Deno infers from `<file>`, in the current folder: the file name without its extension, the
  name of its folder for `main`, `mod`, `index`, and `cli`, and the part before an `@` that does not start the name.
  As in Deno, a missing parent folder comes, an old compiled program is removed first, and a folder or a file that is
  no compiled program stops the compile. The line `Compile <file> to <output>` goes to stderr.
- `--include <path>` adds a module that no static import reaches, as in `deno compile`. It can repeat.
- A compiled program gives each of its arguments to the program. It has no subcommands and no flags of kvik.

## Output and exit codes

- `console.log`, `console.info`, and `console.debug` write to stdout. `console.warn` and `console.error` write to
  stderr. This exists.
- A fault is the name, the message, and the stack on stderr. A fault is an uncaught throw or an unhandled rejection.
  The first fault ends the program with exit code 1, as in Deno.
- An error of kvik itself, such as a missing file, is one line on stderr: `kvik: <text>`. The exit code is 1.
- A bad command line gives the usage on stderr. The exit code is 2.
- At the normal end, the exit code is `exitCode` (see the JavaScript API), else 0.

## When a program ends

A program ends when its main module has run and the event loop has no work that keeps it alive. As in Deno and Node,
this work keeps the loop alive:

- a timer that has not fired, or an interval that is not cleared;
- a native operation that has not settled, such as a read, a write, a `fetch`, or the wait for a child program;
- a listening server of `node:net`, and a read of an open socket;
- an open `Terminal` of `kvik:tui`, until `terminal.close()`.

The loop also runs each pending job of QuickJS, such as a promise reaction, before it ends.

The event loop of `kvik-engine` keeps a count of this work, as the handles of libuv do in Node: a timer that is
referenced, a native operation until it settles, and a `Hold` that a native takes for a socket, a child program, or a
terminal. A turn of the loop runs the phases of Node (timers, posted work, immediates, close callbacks), and after each
callback the ticks and the promise jobs, as Node does; the loop ends when the count is zero and no work waits.

A pending promise with no such work does not keep the loop alive. When the loop ends and the top-level `await` of the
main module has not settled, `kvik run` writes `kvik: the top-level await of <file> never settled` and ends with exit
code 1, as Deno does ("Top-level await promise never resolved").

`Deno.unrefTimer` does not exist yet.

A spawned child program keeps the loop alive until it ends, as in Deno: `spawn` starts the wait for its status at
once. `ChildProcess.unref()` of Deno, which lets the program end first, does not exist yet.

## The JavaScript API

The additions copy the names and the behavior of the `Deno` namespace. A program reads them from `kvik:process`, as
it reads `env` and `Command` now, and from `import.meta`.

| Name | Shape | As in |
| --- | --- | --- |
| `args` | `readonly string[]`: the arguments after `<file>`, or all the arguments of a compiled program | `Deno.args` |
| `exit(code?)` | `(code?: number) => never`: end the process now. The default code is `exitCode`. A code that `exitCode` refuses throws too. | `Deno.exit` |
| `exitCode` | the exit code at the normal end, 0 by default. A set of a value that is not a number throws a `TypeError`, and a set of NaN, a fraction, or a number outside an `i32` throws a `RangeError`. | `Deno.exitCode` |
| `import.meta.main` | `true` in the module that `kvik run` or a compiled program starts | `import.meta.main` |

`import.meta.url`, `import.meta.filename`, and `import.meta.dirname` exist for a file module. A built-in module has only
`import.meta.url` (its `kvik:` name) and `import.meta.main`, which is `false`.

`exit` does not send the `unload` event that `Deno.exit` sends, because kvik has no `unload` event yet.

An importer cannot assign to an import, so `exitCode` needs an object. The default export of `kvik:process` is that
object: it holds each export of the module, and `exitCode` is a property with a getter and a setter. Both forms work:

```ts
import { args, exit } from "kvik:process";
import process from "kvik:process";

process.exitCode = 1;
```

This is the one change from Deno: Deno has the global `Deno`, and kvik has modules. The shape of the default export
is the one of `node:process`, which Deno also gives.

## Import attributes

An import with `type: "json"` or `type: "text"` reads a file that is not a module, as in Node, Deno, and Bun:

```ts
import { version } from "../package.json" with { type: "json" };
import pkg from "../package.json" with { type: "json" };
import text from "../skills/vostro/SKILL.md" with { type: "text" };
const again = await import("../package.json", { with: { type: "json" } });
```

- `type: "json"` takes a `.json` file. The default export is the parsed JSON. Each key of a JSON object is also a named
  export, as in Bun; Node and Deno give only the default export, so code for them uses the default.
- `type: "text"` takes any file. The default export is its text, as in Bun, Deno 2.8, and Node with
  `--experimental-import-text`.
- One file with two types is two modules. An import of the same file and type gives the same module.
- The errors are the ones of Node: a `TypeError` with the code `ERR_IMPORT_ATTRIBUTE_MISSING` for a `.json` file
  without `type: "json"`, `ERR_IMPORT_ATTRIBUTE_UNSUPPORTED` for another type or another key, and
  `ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE` for a `json` type on another file or a type on a built-in module. Another
  key is reported before a wrong type, as in Node. A file that is not JSON throws a `SyntaxError` whose message starts
  with its path. An attribute value that is not a string throws the `TypeError` of QuickJS-NG, whose message differs
  from Node.
- The types of kvik declare a `.md` and a `.txt` import as a `string`. For a `.json` import, set `resolveJsonModule` in
  `tsconfig.json`.

## The terminal interface

- A program that imports no `kvik:tui` does not touch the terminal.
- `await Terminal.open(options)` opens the terminal: raw mode, the alternate screen, and the input reader.
  `terminal.close(text)` restores the terminal, then writes `text` to stdout. A fault, `exit`, an ending signal, and a
  panic also restore it.
- stdin and stdout must be a terminal. Else `Terminal.open` rejects, and the program can catch it.
- `console` writes while the terminal is open break the screen.

## `kvik test`

`kvik test [--filter <text>] [--fail-fast] [paths...]` copies `deno test`. The crate `kvik-test` holds the runner.

- Each path is a test file, or a folder. Below a folder, a test file has the name `{*_,*.,}test.{ts,mts,js,mjs}`, as in
  Deno. A folder whose name starts with `.`, and `node_modules`, stay out. Without a path, the current folder.
- A test file registers its tests with `test` of `kvik:test`, which has the forms, the options (`ignore`, `only`,
  `timeout`), the steps (`t.step`), and the hooks (`beforeAll`, `beforeEach`, `afterEach`, `afterAll`) of `Deno.test`.
  `kvik:assert` copies `@std/assert` 1.0.19, with the text of std without colors (`NO_COLOR`), its diff included. A
  value in a failure shows as `Deno.inspect` shows it, and a thrown value that is no `Error` shows the same way.
- Each file runs in its own runtime, and its tests run one after another, in the order of their registration, as in
  Deno. The runtime has every module, as in `kvik run`.
- The output copies the `pretty` reporter of Deno on stdout: `running N tests from ./file` (a path relative to the
  working folder, as Deno shows it), a line for each test and step, the sections `ERRORS` and `FAILURES`, and the line
  of the counts, with the ignored steps. The `console` output goes between `------- output -------` and
  `----- output end -----`, in the place where it came: before a step, after a step, and so on. The output of the
  top-level code and of the `beforeAll` hooks is `pre-test`, and after the tests of a file it is `post-test`, as in
  Deno. A step that fails because one of its steps failed says `FAILED (due to 1 failed step)`, as a test does.
- A test fails when it throws, when its promise rejects, when a fault comes during it, when it runs past its `timeout`
  (`Test timed out after <n>ms.`), and when the engine is idle with its promise pending (`Promise resolution is still
  pending but the event loop has already resolved.`). A throw outside of a test fails its file (`Uncaught error from
  ./file FAILED`).
- The hooks run as in Deno, also when the filter leaves no test. A `beforeAll` hook that throws fails its file, and no
  test of the file runs. A `beforeEach` hook that throws fails its test, and the `afterEach` hooks run still. An
  `afterEach` hook that throws fails a test that passed. An `afterAll` hook that throws fails its file. A hook that
  throws stops the hooks of its kind.
- `--filter` runs the tests whose name has the text, or matches `/pattern/`; a pattern that does not compile matches no
  test. `only` leaves the tests with `only` of the tests that the filter kept, in each file. `--fail-fast` runs no test
  after the first failed test, not even in a later file, and the `afterAll` hooks run still. A file error does not
  count.
- Exit codes, as in Deno: 0 when each test passed. 1 with `error: Test failed` on stderr after a failure, with
  `error: Test failed because the "only" option was used` when a test has `only`, and with
  `error: No test modules found` without a test file.
- Different from Deno: an error shows its stack, and not the line of the source; a thrown value that is not an `Error`
  shows as text (`str`, not `"str"`); a step that the test does not await has no `INCOMPLETE` line; a test name keeps
  its control characters; the output of a `beforeAll` hook is `pre-test`, but Deno can put it in the block of the first
  test.
- Missing from Deno: `--parallel`, `--watch`, `--coverage`, `--doc`, `--shuffle`, `--shard`, the other reporters, the
  sanitizers, the permissions, `retry`, `repeats`, and `test.each`.

## `kvik compile`

1. Start at `<file>` and at each `--include`. Follow each static `import`, each `export ... from`, and each `import()`
   of a string literal, with a relative or absolute path, as `deno compile` does. The file of an import with attributes,
   such as `type: "json"`, goes in as its text.
2. Strip each `.ts` file, and compile each module to QuickJS bytecode. A module with an import with attributes goes in
   as its JavaScript, and compiles at the start: the bytecode of QuickJS-NG drops import attributes.
3. Copy the running `kvik` binary to the output, and add the bytecode and a trailer to it.

- The payload is a table of modules: the path of each module below the folder of the program, its bytecode (or its
  JavaScript, for a module with an import with attributes), the entry, the text of each file that an import with
  attributes reads, and an alias for each absolute path that a source imports. The name of a module is its path below the virtual folder
  `/kvik-program`, so a relative import in its bytecode resolves among the modules, and a stack names the file in the
  program (`at f (/kvik-program/lib/x.ts:3:5)`), not the folder of the compile, as the virtual folder of a
  `deno compile` stack does. `kvik_core::Program` holds it.
- The trailer holds the engine stamp (with the layout of the payload), its length, the length of the payload as a little-endian `u64`, and the magic
  text `KVIKPROG`. A start of `kvik` reads the end of its own file (on macOS, the bytes before the code signature).
  When it finds the trailer, it runs the payload with each argument, and reads no module file.
- QuickJS bytecode needs the exact engine build. The stamp holds the version of kvik and the commit of QuickJS-NG, and
  a wrong stamp stops the start with an error. quickjs-ng `qjs --compile` and `tjs compile` check only their magic
  text; kvik checks more, because a payload can move to another binary.
- The bytecode keeps its debug data, so a stack has its lines. It drops the source (`JS_WRITE_OBJ_STRIP_SOURCE`, not
  `JS_WRITE_OBJ_STRIP_DEBUG`). The byte order is little-endian.
- `qjs --compile` and `tjs compile` take one file and leave each import out. kvik follows the graph, as Deno does.
- An `import()` of a file that is not in the payload throws. Its error names the file and `--include`.
- On macOS, the output has an ad-hoc signature, as in `deno compile`: `codesign --verify` passes.
- The modules `kvik:*` are in the binary already, so the payload holds only the files of the program.
- A compiled module keeps its path relative to the deepest folder that holds each module of the program (the folder
  of `<file>` when no import leaves it). Its `import.meta.url`, `filename`, and `dirname` are that path below the
  folder of the executable, and an import of such a path finds the module in the program. The entry has
  `import.meta.main` set to `true`, as in Deno. (The compiled entry of txiki.js has `false`; kvik does not copy that.)
- The first version copies the full binary, with the TypeScript stripper. A smaller stub with no stripper comes
  later, with `--target`.

## The Rust API changes

| Change | Why |
| --- | --- |
| `Runtime::wait_for_idle(&self) -> Result<(), Error>` resolves when the engine has no job and no spawned future | `kvik run` ends with it. A host such as yuke does not call it. |
| The timer future ends when no timer is left, and the next timer starts it again | Else the loop is never idle. |
| `Runtime::import_main(path)` imports the entry, whose `import.meta.main` is `true` | The main module of a program, as `load_main_es_module` of `deno_core`. |
| `kvik_process::set_args`, `set_exit_function`, and `exit_code` | The host gives `args`, ends the process at `exit` after its cleanup, and reads `exitCode` at the end. |
| A module table that a host gives at start, from the payload of a compiled program | The loader then reads the program from memory, not from files. |
| `kvik_tui::install(&runtime, Terminal)` with `Terminal::None`, `Terminal::Auto`, and `Terminal::Host(display)` | `Auto` opens the terminal at `Terminal.open`. yuke gives `Host`. |

## Sources

- Deno: https://docs.deno.com/runtime/reference/cli/compile, https://docs.deno.com/api/deno/runtime, and `exit` in
  `ext/os/30_os.js` (the default code is `exitCode`).
- QuickJS runtimes (2026-12-04): quickjs-ng `standalone.js` and `qjs.c` (commit `ce03c99`), txiki.js
  `src/js/run-main/index.js`, `src/vm.c`, and `src/mod_engine.c` (commit `f6108b3`), and LLRT `src/compiler.rs` and
  `src/vm.rs` (commit `589900a`).

## Decided

- Copy Deno (the user, 2026-12-04).
- `exitCode`: the default export of `kvik:process`, as above.
- macOS: an ad-hoc signature, as `deno compile` gives. `codesign` refuses a file with bytes after `__LINKEDIT`
  ("main executable failed strict validation"), so `kvik compile` removes the signature of the copy, appends the
  payload, grows the segment `__LINKEDIT` to the end of the file, and signs with `codesign --force -s -`. `codesign
  --verify --strict` passes, and no dependency comes (`libsui` of Deno would bring `image`, `object`, and others). A
  universal binary stops the compile. (2026-12-04)
- `kvik run` ends at the first fault with exit code 1, as Deno does. A host such as yuke keeps its own choice
  through `set_fault_function`.

## Order of work

Each step is one commit, and `mise run check` passes after each one.

1. The end of the loop: the timer future stops with the last timer, and `Runtime::wait_for_idle`. Tests: a pending
   timer keeps the runtime busy, a cleared interval does not, and a promise that never settles does not.
2. The JavaScript API: `args`, `exit`, `exitCode`, the default export of `kvik:process`, and `import.meta.main`.
3. The crate `kvik-cli` with `kvik run`, `--version`, and `--help`: the fault ends the program, and the exit codes.
4. `Terminal::Auto` in `kvik-tui`: the terminal opens at `Terminal.open` and closes at the end, a fault, an
   `exit`, and a panic.
5. `kvik compile`: the walk of the import graph, the payload, the stamp, the in-memory module table, and the
   signature on macOS.
6. The skill `verify-kvik` in `.agents/skills/`, with the feature map, proved against the binary.
