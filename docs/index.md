---
layout: home
title: Small, fast JavaScript and TypeScript runtime
titleTemplate: ':title | kvik'
description: kvik is a small, fast JavaScript and TypeScript runtime for Node.js scripts, command-line tools, and terminal apps. Run, test, and compile your tools.
hero:
  text: A small, fast JavaScript & TypeScript runtime.
  tagline: Built for Node.js scripts, command-line tools, and terminal apps. Fast startup. Small footprint.
  actions:
    - theme: brand
      text: Get started
      link: /docs/get-started
    - theme: alt
      text: View source
      link: https://github.com/lostcoords/kvik
---

## Run, test, compile.

<div class="command-grid">

<div>

### Run scripts.

JavaScript and TypeScript, directly.

```sh
kvik run hello.ts
```

[Run a script →](/docs/cli#run-a-script)

</div>

<div>

### Test your tools.

Use `node:test` and `node:assert`.

```sh
kvik test
```

[Run tests →](/docs/cli#run-tests)

</div>

<div>

### Share one executable.

No runtime to install on the other end.

```sh
kvik compile -o hello hello.ts
```

[Compile a tool →](/docs/cli#compile-a-tool)

</div>

</div>

## Start fast. Stay small.

For scripts and command-line tools, startup time and memory are part of the workload.

<Benchmarks />

[Full results & methodology →](/docs/benchmarks)

## Start with one file.

Save this as **hello.ts**:

<<< @/public/examples/hello.ts

Run it:

```sh
kvik run hello.ts
```

That's it. Your script prints **Hello, kvik!**

## Familiar Node.js APIs. Terminal included.

Use `node:fs`, `node:child_process`, streams, and `fetch` for the work your scripts already do. Build interactive terminal apps with `kvik:tui`.

Modern JavaScript, including [ES2026 features](/docs/runtime#javascript-support). TypeScript out of the box.

[Explore the standard library →](/docs/runtime)
