---
layout: home
title: A small, fast JavaScript & TypeScript runtime
titleTemplate: ':title | kvik'
description: kvik is a small, fast JavaScript and TypeScript runtime. It runs your scripts and command-line tools, tests them, and compiles them into one executable.
hero:
  text: A small, fast JavaScript & TypeScript runtime.
  tagline: kvik runs your scripts and command-line tools, tests them, and compiles them into one executable.
  image:
    src: /logo.svg
    alt: The kvik cat
  actions:
    - theme: brand
      text: Get started
      link: /docs/get-started
    - theme: alt
      text: View source
      link: https://github.com/lostcoords/kvik
---

## Benchmarks

<Benchmarks />

## Commands

<ToolCards />

## Example

::: code-group

<<< @/public/examples/files.ts

<<< @/public/examples/paths.test.ts

```txt [terminal]
$ kvik run files.ts .
file  files.ts
file  paths.test.ts

$ kvik test
✔ a relative path resolves back to its target (0.238459ms)
ℹ tests 1
ℹ suites 0
ℹ pass 1
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 13.039292

$ kvik compile -o files files.ts
Compile files.ts to files

$ ./files .
file  files
file  files.ts
file  paths.test.ts
```

:::

## Terminal apps

`kvik:tui` is built in. It draws to the terminal and reads keys.

<div class="tui-demo">

<<< @/public/examples/counter.ts

<pre class="terminal-frame" aria-label="The counter app after three presses of the up arrow">

  Count: 3

  ↑ / ↓ to change · q to quit
</pre>

</div>

[Build a terminal app →](/docs/tui)
