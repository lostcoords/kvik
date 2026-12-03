# kvik

A small JavaScript and TypeScript runtime for CLIs and TUIs, on QuickJS ([rquickjs](https://github.com/DelSkayn/rquickjs))
and tokio. kvik gives what rquickjs lacks: the event loop, a module loader that strips TypeScript types, the web
globals, files, processes, sockets, `fetch`, and a terminal interface. Everything else is the API of rquickjs, which
kvik re-exports.

The project is pre-release. Its API changes without a deprecation path.

## Crates

| Crate | What it holds |
| --- | --- |
| `kvik` | The runtime: the engine, the event loop, the loader, the web globals, `kvik:fs`, `kvik:net`, `kvik:process`, and `fetch`. |
| `kvik-tui` | The terminal interface: the display, the frame loop, and the module `kvik:tui`. |
| `kvik-term` | A terminal library for Rust, with no JavaScript: raw mode, an input parser, and a cell grid that diffs frames. |
| `kvik-http` | An HTTP/1.1 client on hyper and rustls. |
| `kvik-build` | The TypeScript stripper and the bake of the built-in modules of a host to bytecode, for a build script. |

The Cargo features of `kvik` select the optional parts: `fetch` (default), `fs`, `net`, and `process`.

## A host

```rust
let runtime = kvik::Runtime::new_with(kvik::Options::default()).await?;
let mut tui = kvik_tui::install(&runtime, Some(display)).await?;
runtime.import("/path/to/main.ts").await?;
tui.show(None);
```

A host adds its own natives with `Runtime::register_native_module`, its built-in modules with
`Runtime::register_modules` and `kvik_build::build` in its build script, and its state with `Runtime::set_app_data`.

## Development

Run every tool through [mise](https://mise.jdx.dev): `mise run check` runs each check that a change must pass. The
pre-commit hook checks the format and the types:

```sh
git config core.hooksPath .githooks
```

## License

MIT
