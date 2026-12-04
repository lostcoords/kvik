# The terminal interface of kvik

Draft of 2026-12-04, for review. It defines the API of the terminal interface before the code changes. The numbers
come from `docs/benchmarks.md`. The items under "Open decisions" need an answer from the user.

## Goals

- Fast: Rust does each heavy part (input parse, cell grid, diff, images, text width and wrap). JavaScript describes
  what to draw.
- One way for every program: `kvik run app.ts` and a compiled program open the terminal themselves. A host writes
  no terminal code, unless it keeps its own display, as yuke does.
- Familiar names: an agent writes a kvik TUI without our docs. The models are ratatui (the terminal and its draw),
  Deno (events as an async iterable, `using`), and the web (`requestAnimationFrame`-like frame requests).
- The terminal always comes back: raw mode, the alternate screen, the cursor, and the mouse modes, after a quit, a
  `close`, an `exit`, a fault, and a panic.

## Decided

- Immediate mode stays: a view draws itself from its state at each frame (the user, 2026-12-04). It is easier to
  control, yuke works with it, and the baseline is far below the frame budget: a full repaint of 200×60 cells takes
  about 2 ms, a scroll of a transcript 0.7 ms, a resize of 1,000 wrapped items 5 ms. A frame of 60 fps has 16.7 ms.
  A part that gets slow moves into Rust behind the same API, as wrap and grapheme width did.
- `using` is fine (TypeScript 5.2, and QuickJS runs it).

## Layers

| Layer | What it holds | State |
| --- | --- | --- |
| `kvik-term` (Rust) | Raw mode, the input parser, the cell grid that diffs frames, kitty images. No JavaScript. | Exists. |
| `kvik:term` (public module) | The terminal of a program: open, events, the frame loop, a canvas, close. | New. It replaces `kvik:internal/term`, whose `term.run`, `text`, `fill`, `cursor`, `quit`, and `suspend` exist. |
| `kvik:tui` (public module) | The framework on `kvik:term`: views, layout, focus, widgets, keys, commands, themes. | Exists. It loses the parts of yuke. |
| `yuke:tui` (yuke) | Owners of plugins, notices, the status bar, the widget registry of other owners. | Moves to yuke. |

## `kvik:term`

```ts
import { open } from "kvik:term";

using terminal = open();
let count = 0;
terminal.draw((canvas) => canvas.text(0, 0, `Count: ${count}`));
for await (const event of terminal.events()) {
  if (event.type === "key" && event.code === "q") break;
  if (event.type === "key" && event.code === "up") count += 1;
  terminal.requestFrame();
}
```

| Member | Shape | Model |
| --- | --- | --- |
| `open(options?)` | Open the terminal: raw mode, the alternate screen, the input reader. A second `open` while one is open throws. | `ratatui::init` |
| `terminal.events()` | `AsyncIterable<TerminalEvent>`: key, mouse, paste, resize, focus, background. A `break` closes nothing. | Deno `for await (const conn of listener)` |
| `terminal.draw(draw)` | Set the draw function, and ask for a frame. Each frame blanks the grid, calls `draw(canvas)`, and writes the changed cells. | `Terminal::draw` of ratatui |
| `terminal.requestFrame(delay?)` | Ask for a frame. Many asks give one frame, at most 60 a second. An input batch draws at once. | `requestAnimationFrame` |
| `terminal.size`, `background`, `truecolor`, `images` | Facts of the terminal now. | |
| `terminal.title`, `copy(text)`, `suspend()` | The window title, OSC 52, ctrl+z. | |
| `terminal.close(text?)` / `[Symbol.dispose]` | Restore the terminal, then write `text` to stdout. The program goes on. | `ratatui::restore` |

The canvas is the one of today: `text`, `fill`, `cursor`, `drawImage`, `region`, `width`, `height`. Each call is a
native call into the cell grid.

The end of the program, `exit`, a fault, and a panic restore the terminal too, so a script can leave out `using`.

## `kvik:tui`

`run()` gives a `Tui` on a terminal that it opens. Its views keep their shape: `{ draw(canvas), layout?, onKey?,
onMouse?, cursor? }`, `setMain`, `overlay`, `dialog`, focus, the widgets (`TextEditor`, `TextView`, `ScrollList`,
`Picker`, `Markdown`, `select`, `prompt`, `confirm`), `keys`, `commands`, `styles` and themes, `clipboard`, images,
`requestFrame`.

Changes:

| Change | Why |
| --- | --- |
| `run(options?)` takes `{ quitKeys }`, default `["ctrl+c ctrl+c"]`. | Today the quit keys and the command name `core:quit` are fixed. |
| `tui.quit(text?)` | Today a program can quit only through the keys or `commands.run("core:quit")`. The quit guards still run. |
| `tui.focus(view)` before the first layout gives the focus at that layout. | Today it returns `false`, and the keys go nowhere. The benchmark `editor.ts` measured nothing because of it. |
| Owners, `notices`, `status`, and `widgets` move to `yuke:tui`. | They are the plugin model of yuke. A program has one owner, so the `<owner>:` prefix is noise. |
| `kvik:tui` builds on `kvik:term` and imports no internal terminal module. | One frame loop, and a program can drop down to `kvik:term`. |

## The Rust API of a host

```rust
kvik_tui::install(&runtime, kvik_tui::Terminal::Auto).await?;          // kvik run, a compiled program
kvik_tui::install(&runtime, kvik_tui::Terminal::Host(display)).await?; // yuke: its display lives across reloads
kvik_tui::install(&runtime, kvik_tui::Terminal::None).await?;          // the text helpers only
```

- `Auto` opens the terminal at `open()` of `kvik:term`, and answers quit and suspend itself. It is the loop of yuke's
  `tui.rs`, moved into kvik-tui.
- The terminal comes back on each way out. `close` and the end of the program drop the terminal of kvik-term, whose
  `Drop` restores it. `std::process::exit` runs no `Drop`, so `exit` and a fault of `kvik run` call
  `kvik_tui::restore()` first. A panic hook calls it too.
- `Host` keeps today's path: `Display`, `DisplayInput`, `DisplayRequest`, and `Tui::show`, for a host that keeps a
  display across runtimes.
- `Display::set_frame_function` gives the cost of each frame (exists).

## How to measure a change

Each change of the frame path gives the numbers of `docs/benchmarks.md` before and after: release builds, 5 runs that
alternate, the median and the range. Budget: p95 latency below 8 ms at 200×60 for each scenario, half of a frame of
60 fps.

## Order of work

1. `Terminal::{Auto, Host, None}`, `kvik_tui::restore`, and the restore on each way out. `kvik run` then runs a TUI
   program.
2. The public `kvik:term` on today's frame loop.
3. `kvik:tui` on `kvik:term`: `quitKeys`, `tui.quit`, focus before the layout.
4. The owners, notices, status, and widget registry move to `yuke:tui`, with the change in yuke.

Each step keeps the benchmark numbers or explains a change.

## Open decisions

1. Events: `for await (const event of terminal.events())`, or the callback of today (`terminal.run({ event, draw })`).
   The async iterable reads as Deno code, and its cost is one promise for each event (microseconds). The callback is
   what yuke uses inside.
2. `open()` and the names `kvik:term` / `kvik:tui`: keep them, or one module with two levels.
3. The parts that move to yuke: owners, `notices`, `status`, and `widgets` (the registry of the widgets of other
   owners). Keep any of them in kvik?
