---
layout: home
title: A small runtime for tools that get things done
titleTemplate: 'kvik · :title'
description: Run JavaScript and TypeScript with fast startup times, a small footprint, and a standard library built for command-line tools and terminal interfaces.
hero:
  text: A small runtime for tools that get things done.
  tagline: kvik runs JavaScript and TypeScript with fast startup times, a small footprint, and a standard library built for command-line tools and terminal interfaces.
  actions:
    - theme: brand
      text: Get started
      link: /docs/get-started
    - theme: alt
      text: View source
      link: https://github.com/lostcoords/kvik
---

<p class="prerelease">PRE-RELEASE · APIs may change.</p>

## Built for the work around your code.

Read files, call APIs, run processes, and build interactive terminal interfaces. kvik brings familiar Node APIs and a built-in TUI library together in one runtime, powered by QuickJS-NG and Rust.

<<< @/guide/examples/files.ts

```sh
kvik run files.ts .
kvik compile --output files files.ts
./files .
```

## Start fast. Stay small.

For scripts and command-line tools, startup time and memory are part of the workload.

<Benchmarks />

[Full results & methodology →](/docs/benchmarks)

<div class="capabilities">

<div>

### TypeScript, directly.

Run `.ts` files without a separate build step. kvik strips types and runs your code. Use `tsc` when you need type checking.

[Run your first script →](/docs/get-started)

</div>

<div>

### Familiar APIs. Terminal included.

Use `node:fs`, `node:child_process`, `fetch`, and more. Build interactive terminal interfaces with `kvik:tui`. CLI helpers are in development.

[Explore the standard library →](/docs/runtime)

</div>

<div>

### One executable to share.

Compile your tool into a standalone executable. The people who run it do not need to install kvik.

[Compile a tool →](/docs/cli#compile-a-tool)

</div>

</div>
