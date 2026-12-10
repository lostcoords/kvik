---
title: Get started
description: Install kvik, run your first TypeScript script, and compile it into one executable.
---

# Get started

kvik is a small, fast JavaScript and TypeScript runtime for scripts, CLIs, and terminal apps.

## Install

Install the latest [nightly build](https://github.com/lostcoords/kvik/releases/tag/nightly):

```sh
curl -fsSL https://kvik.lostcoords.com/install.sh | KVIK_CHANNEL=nightly bash
```

Set `KVIK_CHANNEL=nightly` to select nightly builds. The default channel is `stable`; no stable release is available yet.

The installer supports macOS and Linux (glibc), on arm64 and x86_64. It checks the archive against the release's SHA-256 checksums, then installs `kvik` in `~/.local/bin`. It does not need `sudo` or change your shell configuration.

If that folder is not on your `PATH`, add this line to your shell configuration:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Open a new terminal, then check the installation:

```sh
kvik --version
```

Run the install command again to update. Nightly builds are pre-release and can change. To remove kvik, delete `~/.local/bin/kvik`.

You can also [download an archive](https://github.com/lostcoords/kvik/releases/tag/nightly) or build from source below.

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

Save this as `hello.ts`, or [download the example](/examples/hello.ts):

<<< @/public/examples/hello.ts

```sh
kvik run hello.ts
```

The script prints `Hello, kvik!`.

kvik strips TypeScript types; it does not type-check your program. Use the TypeScript compiler separately for type checking. Only erasable syntax is supported: enums, namespaces, and parameter properties are not. See [TypeScript support](/docs/runtime#modules-and-typescript) for configuration.

JavaScript files run too:

```sh
kvik run main.js
```

## Share an executable

```sh
kvik compile --output hello hello.ts
./hello
```

The output includes the runtime and your modules. Move it to another folder: it does not need the original source files or a separate kvik installation. It targets the same platform as the kvik binary that compiled it.

Files that your program reads at runtime remain external; compilation packages the program, not the contents of your working folder.

## Next steps

- [Command line](/docs/cli): arguments, exit codes, and compilation.
- [Runtime & APIs](/docs/runtime): modules, web globals, and current limits.
- [Terminal interfaces](/docs/tui): draw an interactive screen with `kvik:tui`.
