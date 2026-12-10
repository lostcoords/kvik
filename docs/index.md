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

## Install

```sh
curl -fsSL https://kvik.lostcoords.com/install.sh | KVIK_CHANNEL=nightly bash
```

Nightly builds for macOS and Linux, on arm64 and x86_64. [Install details →](/docs/get-started#install)

## Benchmarks

<Benchmarks />

## Commands

<ToolCards />

## Example

`todocat` lists the TODO comments in a folder, and a cat tells you how many are left. It exits with code 1 while any remain, so you can also run it in CI.

<div class="example-demo">

::: code-group

<<< @/public/examples/todocat.ts

<<< @/public/examples/todocat.test.ts

:::

<div class="terminal-cat">

<pre class="terminal-frame" aria-label="Running, testing, and compiling todocat">
$ kvik run todocat.ts src
cli.ts: // TODO: read token from config
lib/http.ts: // TODO: retry on timeout
 /\_/\
( o.o ) 2 TODOs left
 &gt; ^ &lt;

$ kvik test
✔ the cat says the text (0.117375ms)
ℹ tests 1
ℹ suites 0
ℹ pass 1
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 15.967084

$ kvik compile todocat.ts
Compile todocat.ts to todocat

# Fix both TODOs, then:
$ ./todocat src
 /\_/\
( ^.^ ) 0 TODOs left
 &gt; ^ &lt;
</pre>

</div>

</div>

## Terminal apps

`kvik:tui` is built in. It draws to the terminal and reads keys.

<div class="tui-demo">

<<< @/public/examples/counter.ts

<pre class="terminal-frame" aria-label="The counter app after three presses of the up arrow">

  Count: 3

  ↑↓ to change, q to quit
</pre>

</div>

[Build a terminal app →](/docs/tui)
