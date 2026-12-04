# The terminal interface of kvik

Spec of 2026-12-04. The user approved its shape. It defines the API of the terminal interface before the code
changes. The numbers come from `docs/benchmarks.md`.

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
- One module, `kvik:tui`, with two levels: the class `Terminal` for a program that draws itself, and the framework
  (`Tui`) with views and the shared widgets, so kvik apps that keep the defaults look alike. The layers stay apart in
  the code.
- `Terminal.open(options)` is async and static, as `createCliRenderer` of OpenTUI: the open waits for the probe of the
  terminal, up to 1 s. A bare `open()` does not say what it opens. `Terminal` is a real class with no public
  constructor, as `Deno.FsFile`.
- Callback options, one of each, with the names `on*` that the runtime calls. Rust owns the frame loop, so it calls
  the draw function; events as callbacks too keep one style. The only user of the raw terminal today is the core of
  the framework, which has one handler. Many listeners (`.on(type, listener)`) can come later with no break, when a
  program needs them. Measured: an async iterator of events costs about 2 µs more for each event than a callback, and
  no memory.
- Web key names: `event.key` is `"ArrowUp"`, `"Escape"`, `"Enter"`, `"F1"`, or the character, with `ctrlKey`,
  `altKey`, `shiftKey`, and `metaKey`. The kitty keyboard protocol adds `superKey`, `hyperKey`, and `"F25"` to `"F35"`.
- Owners and the widget registry move to `yuke:tui`. Notices and the status bar stay in kvik as shared widgets.
- The app decides its keys. kvik binds no key to suspend: `terminal.suspend()` and `tui.suspend()` exist, and an app
  that wants ctrl+z binds it, as an app returns `tea.Suspend` in Bubble Tea. The fixed `ctrl+c ctrl+c` and `ctrl+z` of
  `boot.ts` go: they are the keys of yuke, and yuke binds them itself.
- ctrl+c is a key like the others, as in Bubble Tea and ratatui (the user, 2026-12-04). In raw mode the terminal sends
  no SIGINT, so an app gives its user a way out itself, such as `q` or ctrl+c in `onKey`. kvik binds no quit key.
  The framework keeps the commands `quit` and `suspend` and the key sequences, so a consumer binds the keys it wants:
  yuke and vostro add `tui.keys.add("ctrl+c ctrl+c", "quit")` and `tui.keys.add("ctrl+z", "suspend")`.

## Layers

| Layer | What it holds | State |
| --- | --- | --- |
| `kvik-term` (Rust) | Raw mode, the input parser, the cell grid that diffs frames, kitty images. No JavaScript. | Exists. |
| `Terminal` of `kvik:tui` | The terminal of a program: open, events, the frame loop, a canvas, close. | New. It replaces `kvik:internal/term`, whose `term.run`, `text`, `fill`, `cursor`, `quit`, and `suspend` exist. |
| `Tui` of `kvik:tui` | The framework on `Terminal`: views, layout, focus, widgets, keys, commands, themes, notices, status. | Exists. It loses the owners and the widget registry. |
| `yuke:tui` (yuke) | Owners of plugins, the widget registry of other owners. | Moves to yuke. |

## `Terminal`

```ts
import { Terminal } from "kvik:tui";

let count = 0;
using terminal = await Terminal.open({
  onKey(event) {
    if (event.key === "ArrowUp") count += 1;
    if (event.key === "q") terminal.close();
    terminal.requestFrame();
  },
  onResize() {
    terminal.requestFrame();
  },
  onDraw(canvas) {
    canvas.text(0, 0, `Count: ${count}`);
  },
});
```

| Member | Shape | Model |
| --- | --- | --- |
| `Terminal.open(options)` | Open the terminal: raw mode, the alternate screen, the input reader, the probe. A second open while one is open rejects. | `createCliRenderer` of OpenTUI, `ratatui::init` |
| `onKey`, `onMouse`, `onPaste`, `onResize`, `onFocus`, `onBackground` | The event callbacks, one of each. An input batch calls them, then draws one frame. The key and the mouse events have the names of the web: `key`, `ctrlKey`; `mousedown`, `mouseup`, `mousemove`, `wheel`, `button`, `buttons`, `deltaY`. | `KeyboardEvent`, `MouseEvent`, `WheelEvent` |
| `onDraw(canvas)` | The draw of each frame: the frame loop blanks the grid, calls it, and writes the changed cells. | `Terminal::draw` of ratatui |
| `terminal.requestFrame(delay?)` | Ask for a frame. Many asks give one frame, at most 60 a second. An input batch draws at once. | `requestAnimationFrame` |
| `terminal.size`, `background`, `truecolor`, `images` | Facts of the terminal now. | |
| `terminal.title`, `cursor` | The window title, "" for the title of the shell; the cursor, `null` for none. | `document.title` |
| `terminal.copy(text)`, `suspend()` | OSC 52, ctrl+z. | |
| `terminal.close(text?)` / `[Symbol.dispose]` | Restore the terminal, then write `text` to stdout. The program goes on. A second call does nothing. | `ratatui::restore` |

The canvas is the one of today: `text`, `fill`, `cursor`, `drawImage`, `region`, `width`, `height`. Each call is a
native call into the cell grid.

The end of the program, `exit`, a fault, and a panic restore the terminal too, so a script can leave out `using`.

## `kvik:tui`

`await Tui.open(options?)` gives a `Tui` on a terminal that it opens. It replaces `run()`. Its views keep their shape: `{ draw(canvas), layout?, onKey?,
onMouse?, cursor? }`, `setMain`, `overlay`, `dialog`, focus, the widgets (`TextEditor`, `TextView`, `ScrollList`,
`Picker`, `Markdown`, `select`, `prompt`, `confirm`), `keys`, `commands`, `styles` and themes, `clipboard`, images,
`requestFrame`.

Changes:

| Change | Why |
| --- | --- |
| `Tui.open(options?)` binds no quit key and no suspend key of its own. | Today `ctrl+c ctrl+c` and `ctrl+z` are fixed. They are the keys of yuke. |
| `tui.quit(text?)` | Today a program can quit only through the keys or `commands.run("core:quit")`. The quit guards still run. |
| `tui.focus(view)` before the first layout gives the focus at that layout. | Today it returns `false`, and the keys go nowhere. The benchmark `editor.ts` measured nothing because of it. |
| Owners and `widgets` (the registry of the widgets of other owners) move to `yuke:tui`. | They are the plugin model of yuke. A program has one owner, so the `<owner>:` prefix is noise. |
| `notices` and `status` stay, as shared widgets: a toast and a status bar. | Each app wants them, and the shared widgets make kvik apps look alike. |
| Key events have the web names (`key`, `ctrlKey`, …). | Agents know them. yuke changes with them. |
| `Tui` builds on `Terminal`. | One frame loop, and a program can drop down to `Terminal`. |

## The Rust API of a host

```rust
kvik_tui::install(&runtime, kvik_tui::Terminal::Auto).await?;          // kvik run, a compiled program
kvik_tui::install(&runtime, kvik_tui::Terminal::Host(display)).await?; // yuke: its display lives across reloads
kvik_tui::install(&runtime, kvik_tui::Terminal::None).await?;          // the text helpers only
```

- `Auto` opens the terminal at `Terminal.open()`, and answers quit and suspend itself. It is the loop of yuke's
  `tui.rs`, moved into kvik-tui.
- SIGTERM and SIGHUP, from `kill` or a closed terminal window, restore the terminal and end the program. kvik-term
  handles only SIGWINCH and SIGCONT today, so a `kill` leaves the terminal in raw mode.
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

yuke does not change until kvik is complete (the user, 2026-12-04). Then all the breaking changes land in yuke at
once: it takes the view tree and the plugin model from the history of kvik into `yuke:tui`.

1. Done: `Terminal::{Auto, Host, None}`, `kvik_tui::restore`, the restore at each way out and at the ending signals,
   and no fixed quit or suspend key.
2. Done: the public `Terminal`: `await Terminal.open({ onKey, …, onDraw })`, an open on a blocking thread, and the web
   key names.
3. Done, and replaced by step 5: `Layout`, `Block`, `Paragraph`.
4. Done: Rust gives the key events of `Terminal` in the web shape (`termRun` with `web`), and the converter in
   TypeScript is gone. The view tree keeps its own key shape until step 8.
5. Done: the element tree is the helper layer (decided 2026-12-04 after the spike in `docs/benchmarks.md`): `column`, `row`,
   `text`, `box`, `spacer`, and `paint(draw)` for custom drawing (named after the paint worklets of CSS, so it does not
   shadow the parameter `canvas` of `onDraw`), given to `canvas.render(tree)` in `onDraw`. Sizes
   are `width` and `height` (cells or `"50%"`), `grow`, `gap`, `padding`, `align`; a box has `title` and
   `borderStyle` (`single`, `double`, `rounded`, `heavy`). The names are the words of CSS flexbox and of OpenTUI, not
   of Swift. `Layout`, `Block`, and `Paragraph` leave the public API.
   Rust resolves the styles while it reads the tree, once for each different style in a render.
6. Done: `image(bitmap, options)`: an element that draws an `ImageBitmap` (kitty images, else half-blocks), and
   takes the rows of its aspect at its width, as `tui.imageRows` gives them. `Terminal.createImageBitmap` makes one.
   A width or a height of a child counts on both axes now, in a stack and in a box, as in CSS.
7. Done: `list(items, { state })` with `ListState`, as ratatui: the program owns the state, and Rust reads only the rows that
   fit, so a list of 100,000 items costs what its shown rows cost.
8. Done: `input` and `textarea` with `InputState` and `TextareaState`, with the names of `HTMLInputElement`
   (`value`, `selectionStart`, `selectionEnd`, `selectionDirection`, `setSelectionRange`, `setRangeText`, `select`).
   Rust draws the text, the selection, and the cursor, and moves the scroll so the caret shows.
   Done: `layers(children, { align })`, as `ZStack` of SwiftUI, for a dialog over a screen. Each later layer takes its
   own size, sits where `align` says, and covers what is below it. The tree records each draw in its order and draws
   them after the styles of lists and inputs resolve, so a later layer covers a list or an input below it (about 3% more
   draw time on `widgets`, the same bytes). A `paint` element still draws after the whole render.
   Done: one name for each idea and fewer `undefined`. `ListState` has `selectedIndex` (-1 for none, as
   `HTMLSelectElement`), `scroll` (as the input and the text), and `length` from the render, so `selectLast` and
   `PageDown` cut at once. `terminal.title` is "" and `terminal.cursor` is `null` without a value. `box` takes its
   child: an empty box is `box(spacer(), options)`.
   Next: `table`, `tabs`, `progress`, `spinner`, `markdown`, the toast, the status bar, and the key bindings with their help. Later: an `id` on an element, and
   `render` gives the rect of each id, for the mouse.
9. kvik drops the view tree and the plugin model.
10. yuke: one change to the new kvik.

Each step keeps the benchmark numbers or explains a change.

## The two layers

The user's plan: a terminal layer that anyone builds on, as ratatui's `Terminal`, `Frame`, and `Buffer`; and helpers
that make TUIs easy to build and alike, as ratatui's widgets and layout, and Bubbles and Lip Gloss of Bubble Tea.
Sources: `/tmp/tui-layers-research/report.md` (ratatui 0.29, Bubble Tea 1.3.10, Bubbles 0.21, Lip Gloss 1.1, with
links) and `/tmp/tui-audit/report.md` (each part of today's `kvik:tui`, and its uses in yuke).

### Layer 1: `Terminal`

| Part | Today | Proposal |
| --- | --- | --- |
| Open, events, close, size, colors, suspend | `run()`, `kvik:internal/term` | `Terminal.open({ onKey, onMouse, onPaste, onResize, onFocus, onBackground, onDraw })`, as decided. |
| Drawing | `Canvas`: `text`, `fill`, `drawImage`, `region`, `cursor` | Keep. A `Rect` (`{ column, row, width, height }`) for each area, as ratatui's `Rect`. |
| Styles | `Style`, `Color`, palette names | Keep `Style` and `Color` here. Themes go to layer 2. |
| Images | `createImageBitmap`, `createLiveImage`, `imageRows` | Keep: the terminal draws them. |
| Clipboard, title | `clipboard`, `setTitle` | Keep, on the terminal. |
| Test frames | `Frame`, `ScreenCell` | Keep, for tests of a program. |
| Host paths | `askHost`, `host` events, `snapshot` | Move to the host API of yuke. A program has no host. |

### Layer 2: helpers

Widgets in the shape of ratatui: a widget draws into an area from its state, and the program gives it the keys of the
focused part, as a Bubbles parent gives a message to its focused child.

```ts
const [header, body, footer] = Layout.vertical([Length(1), Fill(1), Length(1)]).split(canvas.area);
list.draw(canvas, body);
help.draw(canvas, footer, keys);
// in onKey: if (!keys.handle(event)) list.onKey(event);
```

| Helper | Today | Proposal | Model |
| --- | --- | --- | --- |
| Layout | `stack(direction, children)`, `Placement` | `Layout.vertical` / `horizontal` with `Length`, `Fill`, `Min`, `Max`, `Percentage` | ratatui `Layout`, `Constraint` |
| Block, border, title | none | `Block` | ratatui `Block` |
| Text, paragraph | `TextView` (transcript), `wrap`, `truncate` | `Paragraph` for wrapped text; `TextView` stays for long documents | ratatui `Paragraph` |
| List | `ScrollList` | `List` with a selection, on `ScrollList` | ratatui `List`, Bubbles `list` |
| Table | none | `Table` | ratatui `Table`, Bubbles `table` |
| Tabs | none | `Tabs` | ratatui `Tabs` |
| Text input | `TextEditor` | `TextInput` (one line) and `TextArea` (many lines), both on `TextEditor` | Bubbles `textinput`, `textarea` |
| Viewport | `ScrollList`, `TextView` | `Viewport`: scroll any content | Bubbles `viewport` |
| Markdown | `Markdown` | Keep | |
| Fuzzy picker | `Picker`, `fuzzyMatch` | Keep | Bubbles `list` with a filter |
| Spinner, progress | `spinner` | `Spinner`, and a new `Progress` | Bubbles `spinner`, `progress` |
| Dialogs | `dialog`, `select`, `prompt`, `confirm` | `Dialog`, a widget that draws over the screen. The promise helpers stay in yuke. | ratatui popup: `Clear`, `Block` |
| Toast, status bar | `notices`, `status` | `Toast`, `StatusBar` | |
| Key bindings and help | `commands`, `keys` with owners | `KeyMap`: bindings with help text, sequences, and `handle(event)`; `Help` draws them | Bubbles `key`, `help` |
| Themes | `styles`, themes, palette groups | Named styles that each widget reads, light and dark | Lip Gloss adaptive colors |

### Move to yuke

The view tree and focus path, mounts, owners and the `<owner>:` names, the widget registry (no use in yuke modules),
the quit guards, the snapshot of a reload, `askHost` and host values, the cross-owner run of a command, and the
promise dialogs `select`, `prompt`, and `confirm`.

### Remove

`addInputHandler`, `addFocusListener`, and `setTitle` of `Tui` have no use in yuke modules: the program has `onKey`,
and the title is on `Terminal`. In a dialog, ctrl+c acts as esc (`core.ts`): a key that kvik chooses, so it goes.

### Who routes the keys

Decided (the user, 2026-12-04): kvik gives a general API for TUIs, and yuke stays the specific one. yuke is a coding
agent that its users hack, so its plugin model is not what a TUI usually needs. The rule: code of yuke that stays
general moves to kvik; the rest stays in yuke.

- The program draws each widget into its area and routes the keys to the part that has the focus, as in ratatui and
  Bubble Tea. kvik has no tree of views, no mounts, and no owners.
- The view tree of today's `Tui` (`setMain`, `wrapRoot`, `overlay`, the focus path, mounts, owners, the cross-owner
  commands and widgets, quit guards, snapshots) stays in yuke as `yuke:tui`.
- General widgets of yuke come to kvik as layer 2: the editor (`TextInput`, `TextArea`), `TextView`, `Markdown`,
  `Picker`, `Spinner`, and the toast and the status bar. Each one draws into an area from its state and takes the
  keys that the program gives it.
- A dialog is a widget that draws over the screen, as a ratatui popup (`Clear` and `Block`); while it shows, the
  program gives it the keys. The promise helpers `select`, `prompt`, and `confirm` need the view tree, so they stay in
  yuke until a general shape shows up.
