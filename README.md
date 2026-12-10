# kvik

A small JavaScript and TypeScript runtime for CLIs and TUIs, on [QuickJS-NG](https://github.com/quickjs-ng/quickjs)
and tokio. kvik has its own binding to the engine, `kvik-engine`, with the event loop of Node, and adds a module loader
that strips TypeScript types, the web globals, the modules of Node (`node:fs`, `node:path`, …), processes, sockets,
`fetch`, and a terminal interface.

The project is pre-release. Its API changes without a deprecation path.

## Crates

The workspace has a core and one module crate for each group of runtime modules. Utility crates hold the engine, the
build step, the HTTP client, and the terminal implementation.

| Crate | What it holds |
| --- | --- |
| `kvik-cli` | The `kvik` binary: `kvik <file>`, `kvik test`, and `kvik compile`. See `docs/cli.md`. |
| `kvik-test` | The test runner `kvik test` and the module `node:test`. |
| `kvik` | The umbrella crate re-exports the core and module crates. `install` adds their modules with Cargo features. |
| `kvik-core` | The runtime, event loop, loader, timer globals, `node:module`, and module registration. |
| `kvik-web` | Web globals: `console`, `performance`, events, `AbortController`, streams, text encoding, and `URL`. |
| `kvik-fetch` | The globals `fetch`, `Headers`, `Request`, and `Response`, using a `kvik-http` client. |
| `kvik-node` | `node:` assert, async_hooks, buffer, events, os, path, readline, stream, string_decoder, timers, url, util. |
| `kvik-fs` | `node:fs` and `node:fs/promises`. |
| `kvik-net` | `node:net`, with TCP and Unix sockets. |
| `kvik-process` | `node:process`, `node:child_process`, and `node:tty`, plus the global `process`. |
| `kvik-tui` | The terminal interface and the module `kvik:tui`. |
| `kvik-engine` | The safe Rust API over QuickJS-NG. It provides no JavaScript modules. |
| `kvik-engine-sys` | The raw QuickJS-NG bindings. It provides no JavaScript modules. |
| `kvik-term` | Rust terminal support: raw mode, input parsing, and a cell grid. No JavaScript modules. |
| `kvik-http` | A Rust HTTP/1.1 client on hyper and rustls. No JavaScript modules. |
| `kvik-build` | The TypeScript stripper and module bytecode builder. No JavaScript modules. |

Each module crate has one `install(&runtime)` function, its TypeScript in `modules/`, and its native module under
`kvik:internal/`. TypeScript checks imports against the implementations through `tsconfig.base.json`; `types/` keeps
the native declarations and the global aliases. Install `kvik-web` before `kvik-fetch`, `kvik-fs`, `kvik-node`,
`kvik-net`, `kvik-process`, and `kvik-test`. `kvik-tui` has no extension dependency. An install without a required
extension panics with the name of the missing extension.

## A host

```rust
let runtime = kvik::Runtime::new(kvik::Options::default())?;
kvik::install(&runtime).await?;
let mut tui = kvik::tui::install(&runtime, kvik::tui::Terminal::Host(display)).await?;
runtime.import_main("/path/to/main.ts").await?;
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
