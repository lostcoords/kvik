# kvik

A small JavaScript and TypeScript runtime for CLIs and TUIs, on QuickJS ([rquickjs](https://github.com/DelSkayn/rquickjs))
and tokio. kvik gives what rquickjs lacks: the event loop, a module loader that strips TypeScript types, the web
globals, the modules of Node (`node:fs`, `node:path`, …), processes, sockets, `fetch`, and a terminal interface.
Everything else is the API of rquickjs, which kvik re-exports.

The project is pre-release. Its API changes without a deprecation path.

## Crates

Each part has its own crate, so a change, a review, and a rebuild stay in one place. The crates follow the model of
Deno: a core, and a crate for each group of modules.

| Crate | What it holds |
| --- | --- |
| `kvik-cli` | The binary `kvik`: `kvik run main.ts` runs a program, and `kvik test` runs test files. See `docs/cli.md`. |
| `kvik-test` | The test runner, as `deno test`, and the modules `kvik:test` (as `Deno.test`) and `kvik:assert` (as `@std/assert`). |
| `kvik` | The umbrella: it re-exports the crates below with Cargo features, and `kvik::install` adds their modules. |
| `kvik-core` | The runtime: the engine, the event loop, the loader, the timers, and the registration of modules. |
| `kvik-web` | The web globals: `console`, `performance`, events, `AbortController`, streams, `TextEncoder`, `URL`. |
| `kvik-fetch` | `fetch`, `Headers`, `Request`, and `Response`, on a `kvik-http` client that the host gives. |
| `kvik-node` | The modules of Node that need no system call: `node:buffer`, `node:path`, `node:url`, and the global `Buffer`. |
| `kvik-fs` | The modules `node:fs` and `node:fs/promises`. |
| `kvik-net` | The module `kvik:net`: Unix sockets. |
| `kvik-process` | The module `kvik:process`, and the start and the signals of child programs. |
| `kvik-tui` | The terminal interface: the display, the frame loop, and the module `kvik:tui`. |
| `kvik-term` | A terminal library for Rust, with no JavaScript: raw mode, an input parser, and a cell grid that diffs frames. |
| `kvik-http` | An HTTP/1.1 client on hyper and rustls, with no JavaScript. |
| `kvik-build` | The TypeScript stripper and the bake of the built-in modules of a crate to bytecode, for a build script. |

Each module crate has one `install(&runtime)` function, its TypeScript in `modules/`, its declarations in `types/`,
and its native module `kvik:internal/<crate>/native`. Install `kvik-web` first: the other modules build on it, and an
install without it panics with the name of the missing extension.

## A host

```rust
let runtime = kvik::Runtime::new_with(kvik::Options::default()).await?;
kvik::install(&runtime).await?;
let mut tui = kvik::tui::install(&runtime, kvik::tui::Terminal::Host(display)).await?;
runtime.import("/path/to/main.ts").await?;
tui.show();
```

A host adds its own modules as a `kvik_core::Extension` with `Runtime::install`: a name, the extensions that it needs
first, the modules that `kvik_build::build` baked in its build script, its native module, and an optional module that
adds globals. It adds its state with `Runtime::set_app_data`.

## Development

Run every tool through [mise](https://mise.jdx.dev). A change must pass `mise run check` (the format, the lints, the
types, the docs, and the dependencies) and `mise run test`. `mise run fmt` formats the code. The pre-commit hook
checks the format and the types of the staged files, and the commit-msg hook checks the Conventional Commit subject:

```sh
git config core.hooksPath .githooks
```

## License

MIT
