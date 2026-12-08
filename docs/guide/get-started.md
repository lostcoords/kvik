---
title: Get started
description: Build kvik from source, run your first TypeScript script, and compile it into one executable.
---

# Get started

kvik is a small JavaScript and TypeScript runtime for command-line tools, automation, and terminal interfaces.

::: warning Pre-release
APIs may change. Binary releases and an installer are not available yet. Build kvik from source to try it.
:::

## Build from source

Install [Git](https://git-scm.com/) and [mise](https://mise.jdx.dev/getting-started.html). You also need a C compiler and the development tools for your system. On macOS, install the Xcode Command Line Tools with `xcode-select --install`.

```sh
git clone https://github.com/lostcoords/kvik.git
cd kvik
mise trust
mise install
mise exec -- cargo build --release -p kvik-cli
mise exec -- ./target/release/kvik --version
```

The binary is `target/release/kvik`. Copy it to a folder on your `PATH`, or use its full path in the commands below.

kvik currently targets 64-bit Unix systems. The published [benchmark results](/docs/benchmarks) were measured on macOS arm64.

## Run a TypeScript script

Save this as `files.ts`, or [download the example](/examples/files.ts):

<<< @/public/examples/files.ts

Run it with a folder as its first argument:

```sh
kvik run files.ts .
```

The script prints each entry in the folder. Change `.` to another path to list that folder instead.

kvik strips TypeScript types; it does not type-check your program. Use the TypeScript compiler separately for type checking. Only erasable syntax is supported: enums, namespaces, and parameter properties are not. See [TypeScript support](/docs/runtime#modules-and-typescript) for configuration.

JavaScript files run too:

```sh
kvik run main.js
```

## Share an executable

```sh
kvik compile --output files files.ts
./files .
```

The output includes the runtime and your modules. Move it to another folder: it does not need the original source files or a separate kvik installation. It targets the same platform as the kvik binary that compiled it.

Files that your program reads at runtime remain external. Compiling the script does not package the contents of the folder that it lists.

## Next steps

- [Command line](/docs/cli): arguments, exit codes, and compilation.
- [Runtime & APIs](/docs/runtime): modules, web globals, and current limits.
- [Terminal interfaces](/docs/tui): draw an interactive screen with `kvik:tui`.
