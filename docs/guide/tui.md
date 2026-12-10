---
title: Terminal interfaces
description: Build an interactive terminal screen with kvik:tui, input callbacks, and a Rust-backed drawing loop.
---

# Terminal interfaces

`kvik:tui` is the built-in library for interactive terminal applications. It provides a terminal screen, keyboard and mouse input, a frame loop, a drawing canvas, and layout helpers.

Importing it does not open the terminal. `Terminal.open()` does.

## Draw a counter

Save this as `counter.ts`, or [download the example](/examples/counter.ts):

<<< @/public/examples/counter.ts

Run it in an interactive terminal:

```sh
kvik run counter.ts
```

Press the up or down arrow to change the count. Press `q` or Ctrl+C to close the screen.

## How drawing works

`onDraw` receives a canvas measured in terminal cells, starting at column 0 and row 0. Each frame starts with a blank grid. Draw the current state, then let kvik write the changed cells to the terminal.

Call `terminal.requestFrame()` after your state changes. Multiple requests can share one frame. Do not keep or use the canvas outside `onDraw`.

For richer screens, the library includes elements, state objects, text wrapping, Markdown, and image helpers. See the [public type declarations](https://github.com/lostcoords/kvik/blob/main/crates/kvik-tui/types/tui.d.ts) for the available interfaces.

## Close the screen

`terminal.close()` restores the terminal. You can pass text to write after the screen closes:

```ts
terminal.close("Done.\n");
```

The runtime also restores the terminal at process exit and on a fault. Still give the user a clear quit key: in raw mode, Ctrl+C arrives as an input event rather than automatically ending the process.

Both stdin and stdout must be terminals. `Terminal.open()` rejects when the program runs with redirected input or output. Avoid `console.log` while the screen is open; it writes outside the drawing loop.

## Compile the app

TUI programs compile in the same way as other tools:

```sh
kvik compile --output counter counter.ts
./counter
```

The output includes the terminal library. Its users do not need a separate kvik installation.
