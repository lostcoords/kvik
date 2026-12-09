---
layout: home
title: A small, fast JavaScript & TypeScript runtime
titleTemplate: ':title | kvik'
description: kvik is a small, fast JavaScript and TypeScript runtime for scripts, CLIs, and terminal apps. Run, test, and compile.
hero:
  text: A small, fast JavaScript & TypeScript runtime.
  tagline: For scripts, CLIs, and terminal apps. Run, test, and compile.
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

## Start fast. Stay small.

<Benchmarks />

## Three tools, one binary.

<ToolCards />

## See it work.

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

## Terminal apps, included.

Draw, read keys, and redraw with `kvik:tui`. No extra package.

<div class="tui-demo">

<<< @/public/examples/counter.ts

<pre class="terminal-frame" aria-label="The counter app after three presses of the up arrow">

  Count: 3

  ↑ / ↓ to change · q to quit
</pre>

</div>

[Build a terminal app →](/docs/tui)
