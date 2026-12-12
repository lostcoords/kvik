# Benchmarks

How to measure kvik, and the numbers of each baseline. A change that claims a speedup gives its before and after with
this method: release builds, 5 or more runs that alternate between the two builds, the median and the range, the count
of errors, and the limiter (pstack `benchmark-checklist`).

## The frame path of `kvik:tui`

`crates/kvik-tui/examples/frames.rs` runs a scenario script on a display with no terminal. It sends one `down` key at a
time, waits for its frame, and reports p50, p95, and max of each phase:

- `input`: the JavaScript event handlers of the frame.
- `draw`: the JavaScript draw, its layout included.
- `render`: the render of the cell grid to the bytes of the terminal (Rust).
- `latency`: the wall time from the key to the end of its frame.
- `bytes`: the bytes of each frame. A frame with no bytes changed nothing, so the scenario did no work.

The timings come from `Display::set_frame_function`, which any host can use.

```sh
mise exec -- cargo build --release -p kvik-tui --example frames
./target/release/examples/frames crates/kvik-tui/examples/frames/list.ts
./target/release/examples/frames --frames 500 --size 120x40 --json crates/kvik-tui/examples/frames/canvas.ts
./target/release/examples/frames --input type crates/kvik-tui/examples/frames/editor.ts
./target/release/examples/frames --input resize crates/kvik-tui/examples/frames/resize.ts
```

`--input` chooses the input of each frame: `down` (the default) presses the down key, `type` types the letters of a
text, and `resize` changes the width between 3/4 of `--size` and all of it.

The scenarios are in `crates/kvik-tui/examples/frames/`:

Each scenario opens a `Terminal`. Until KVIK-13, `canvas`, `list`, `markdown`, and `editor` drew through `run()` and
its views, and `transcript.ts` measured a `TextView`, which moved to yuke with the view tree.

- `canvas.ts`: a full screen of styled words with `canvas.text`, and no element. Each key moves every row.
- `list.ts`: a `text` element of 1,000 lines that wrap to one to three rows. Each key scrolls one row.
- `markdown.ts`: one `Markdown` of 400 blocks (headings, paragraphs, lists, code, quotes), its rows kept for each
  width, and the shown rows drawn by a `paint` element. Each key scrolls one row.
- `editor.ts`: a `textarea` that fills the screen. Run it with `--input type`.
- `resize.ts`: the text of `list.ts`. Run it with `--input resize`, so each frame wraps every line at a new width.
- `widgets.ts`: the element tree on a `Terminal`: a column with a box, a row of two boxes, one of them with 200 lines
  that wrap at each frame, and a footer. Each key scrolls one row. `kvik <file>` runs it as a demo, and `q` quits. (Until
  the element tree, it drew the same screen with `Layout`, `Block`, and `Paragraph`; its numbers in the baseline
  table are of that version.)
- `items-canvas.ts` and `items-tree.ts`: 1,000 items, the shown rows drawn with `canvas.text`, against all 1,000 items
  as text elements of a column.
- `list-1k.ts` and `list-100k.ts`: a `list` of 1,000 and of 100,000 items with a `ListState`. Each key selects the
  next item.

yuke-rs `notes/tui-performance-handoff.md` has two lessons of an earlier session: macOS `sample` does not find the
cost, which sits in many short JavaScript calls, so timers in the code do; and timers in a busy process tree coalesce.

### Baseline of 2026-12-04

Apple arm64, 8 cores, load average 5 to 7.5 (other builds ran). Release profile, 200×60 cells, 300 frames for each
run, 5 runs for each scenario, alternating. Median of the runs (range of the runs). No errors in any run.

| Scenario | draw p50 ms | draw p95 ms | render p50 ms | latency p95 ms | bytes p50 |
| --- | --- | --- | --- | --- | --- |
| canvas | 1.855 (1.811–1.881) | 1.966 (1.917–1.969) | 0.174 (0.172–0.178) | 2.161 (2.111–2.168) | 52,741 |
| list | 0.157 (0.155–0.159) | 0.170 (0.161–0.182) | 0.048 (0.047–0.049) | 0.238 (0.227–0.258) | 9,347 |
| markdown | 0.263 (0.259–0.267) | 0.278 (0.271–0.283) | 0.037 (0.037–0.039) | 0.336 (0.325–0.344) | 5,265 |
| transcript | 0.663 (0.658–0.678) | 0.708 (0.696–0.730) | 0.042 (0.042–0.043) | 0.768 (0.757–0.800) | 7,525 |
| editor | 0.043 (0.042–0.046) | 0.049 (0.046–0.056) | 0.020 (0.020–0.021) | 0.181 (0.174–0.187) | 51 |
| resize | 4.785 (4.746–4.865) | 5.030 (4.907–6.642) | 0.043 (0.043–0.043) | 5.086 (4.973–6.703) | 13,941 |
| widgets | 0.556 (0.545–0.576) | 0.581 (0.564–1.119) | 0.048 (0.048–0.051) | 0.642 (0.623–1.223) | 7,262 |

The input handlers take about 0.01 to 0.02 ms, except in `editor`, where the key handler of the editor takes about
0.08 ms of its 0.18 ms.

Reading:

- Each scenario stays below a frame of 60 fps (16.7 ms). The worst one, a resize of a list of 1,000 wrapped items,
  takes about 5 ms: a new width wraps each item again. A full repaint of 200×60 cells from about 1,700 `canvas.text`
  calls takes about 2 ms.
- JavaScript is the limiter: the draw is 85% to 95% of the latency, as yuke measured (about 85% of a frame).
- The widgets draw only the shown rows from their cache, so a scroll costs well under 1 ms, also in a transcript.
  yuke measured about 2.9 ms of draw for its real chat at 200×60, which has more styles and a larger session.
- `editor.ts` first measured nothing: `tui.focus` returns `false` before the first layout, so the keys went nowhere
  and each frame wrote 0 bytes. A frame with 0 bytes is the sign of a scenario that does no work.
- `widgets` (added later on the same day, load 6.5, 5 runs alternating with `canvas`, which measured 1.811 ms of
  draw at p50, as before): the `Paragraph` wraps its whole text at each frame, as the `Paragraph` of ratatui does, and
  still draws in 0.56 ms.
- Not covered: images.

### Spike: an element tree that Rust lays out (2026-12-04)

The question: should `onDraw` give a tree of plain objects (`column`, `row`, `text`, `box`, as FTXUI and SwiftUI
describe a screen) that Rust lays out and draws in one call, instead of rect arithmetic and many canvas calls? The
spike is `kvik:internal/tui/elements` and `src/term/tree.rs`. Only the benchmark imports it: the harness sets
`internal_imports`.

Each pair draws the same screen: at 200×60 both write the same bytes (740,542 and 298,619 over 100 frames). At 80×24,
`widgets-tree` writes 1,098 bytes for each frame and `widgets` 1,208: the two wrap a few rows differently.

Release, load average 3.6, 5 runs for each scenario and size, alternating, 300 frames each. Median (range). No errors.

| Scenario | Size | draw p50 ms | draw p95 ms | latency p95 ms | bytes/frame | peak RSS MB |
| --- | --- | --- | --- | --- | --- | --- |
| widgets (canvas helpers) | 80×24 | 0.435 (0.413–0.447) | 0.762 (0.467–1.101) | 0.811 (0.489–1.132) | 1,208 | 6.2 |
| widgets-tree | 80×24 | 0.195 (0.185–0.197) | 0.204 (0.191–0.217) | 0.227 (0.214–0.242) | 1,098 | 6.2 |
| items-canvas | 80×24 | 0.058 (0.055–0.060) | 0.064 (0.059–0.082) | 0.086 (0.080–0.109) | 1,154 | 5.8 |
| items-tree (1,000 elements) | 80×24 | 1.063 (1.000–1.091) | 1.141 (1.024–1.165) | 1.160 (1.045–1.185) | 1,154 | 6.7 |
| widgets (canvas helpers) | 200×60 | 0.573 (0.538–0.586) | 0.616 (0.572–0.692) | 0.677 (0.636–0.755) | 7,262 | 6.5 |
| widgets-tree | 200×60 | 0.265 (0.252–0.267) | 0.287 (0.261–0.318) | 0.351 (0.322–0.391) | 7,262 | 6.6 |
| items-canvas | 200×60 | 0.132 (0.129–0.134) | 0.152 (0.131–0.363) | 0.201 (0.175–0.471) | 2,851 | 6.1 |
| items-tree (1,000 elements) | 200×60 | 1.098 (1.055–1.140) | 1.216 (1.105–1.651) | 1.256 (1.147–1.752) | 2,851 | 7.2 |

The limiter of `items-tree`, 200×60, 3 runs of 200 frames: building the 1,000 objects in JavaScript takes 0.48 ms with
no draw; the rest, about 0.55 ms, is Rust reading each object through the engine. The same tree with only the 60 shown
rows draws in 0.108 ms, below `items-canvas` (0.132 ms).

Reading:

- A tree of the shown content is faster than the canvas helpers: 2.2 times for `widgets` (0.265 ms against 0.573 ms
  at 200×60), because the layout, the wrap, and each draw run in Rust in one call. Its draw p95 is steadier too.
- A tree costs about 1 µs for each element, whether it shows or not. A program that puts 1,000 rows in the tree pays
  about 1 ms. So a long list needs a widget that gives the tree only the shown rows, as a virtual list does.
- Memory: at most 0.6 MB more peak RSS, in the 1,000-element case.
- Every case stays far below a frame of 60 fps (16.7 ms).

### The public element tree (2026-12-04)

`canvas.render(tree)` resolves the style of each text and box in the theme, as `canvas.text` does, before Rust reads
the tree. Load average 6.6 to 8 (other sessions built), so the numbers are noisy; `canvas` measured 2.378 ms of draw at
p50 in the same runs, against 1.811 ms in the baseline. 5 runs, alternating, no errors.

| Scenario | draw p50 ms | draw p95 ms | latency p95 ms |
| --- | --- | --- | --- |
| widgets (element tree) | 0.300 (0.276–0.334) | 0.856 (0.407–0.962) | 1.030 (0.520–1.206) |
| items-canvas | 0.145 (0.136–0.344) | 0.575 (0.164–0.747) | 0.678 (0.209–0.973) |
| items-tree (1,000 elements) | 2.786 (2.671–4.572) | 6.607 (5.702–9.747) | 6.673 (5.965–10.976) |

`items-tree` costs more than in the spike (1.098 ms), and more than the noise explains. The limiter, 5 runs of 200
frames at load 8: the scenario writes a new style object for each row, and the cache of the theme keys a style object by
its identity, so each one misses. The same tree with one shared style object draws in 2.094 ms against 3.865 ms. The rest
is the pass in JavaScript that resolves and writes a `cell` on each of the 1,000 elements. A screen of shown content
(`widgets`) stays near the spike (0.300 ms against 0.265 ms).

### Styles resolved in Rust (2026-12-04)

Rust now resolves the style of each element while it reads the tree: an element with no style takes the base style, and
each different style calls the theme of the JavaScript once in a render, through a key of its fields. The pass in
JavaScript and its writes on each element are gone. Old build against new build, the same scenario files, load
average 8 to 10, 5 runs, alternating; each pair wrote the same bytes, so the output did not change. No errors.

| Scenario | old draw p50 ms | new draw p50 ms | old latency p95 ms | new latency p95 ms |
| --- | --- | --- | --- | --- |
| widgets | 0.305 (0.278–0.315) | 0.282 (0.265–0.297) | 0.497 (0.379–0.775) | 0.400 (0.342–0.415) |
| items-tree (1,000 elements) | 2.376 (2.148–2.443) | 1.164 (1.065–1.265) | 2.641 (2.516–3.559) | 1.414 (1.342–2.657) |
| items-canvas (no tree) | 0.145 (0.132–0.148) | 0.142 (0.134–0.145) | 0.215 (0.186–0.264) | 0.214 (0.200–0.716) |

`items-tree` is back at the cost of the spike (1.098 ms): about 1 µs for each element, which Rust spends reading it.

### The list element (2026-12-04)

`list-1k.ts` and `list-100k.ts`: a `list` of 1,000 and of 100,000 items with a `ListState`; each down key selects the
next item. Rust reads only the items that show. Load average 5 to 6, 5 runs, alternating, 300 frames each, no errors.

| Scenario | draw p50 ms | draw p95 ms | latency p95 ms | bytes p50 | peak RSS |
| --- | --- | --- | --- | --- | --- |
| list-1k | 0.044 (0.038–0.074) | 0.045 (0.045–0.135) | 0.112 (0.086–0.257) | 2,076 | 6.1 MB |
| list-100k | 0.044 (0.038–0.046) | 0.046 (0.040–0.047) | 0.086 (0.083–0.091) | 2,076 | 19.5 MB |
| items-canvas | 0.130 (0.128–0.135) | 0.134 (0.132–0.484) | 0.180 (0.171–0.574) | 2,851 | 6.0 MB |
| items-tree | 1.055 (1.027–1.088) | 1.109 (1.062–1.174) | 1.153 (1.105–1.222) | 2,851 | 6.9 MB |

- The count of items does not change the cost of a frame. The RSS of `list-100k` is the array of 100,000 strings that
  the scenario makes, not a cost of the frames.
- A list draws in a third of the time of the rows drawn with `canvas.text` in JavaScript, and in a 24th of the time of
  1,000 text elements.
- The bytes differ from `items-*`: a down key in a list moves the selection, and the rows scroll only when the
  selection passes the last shown row, so most frames change two rows.

### The scenarios on `Terminal` (KVIK-13, 2026-12-05)

The view tree left kvik, so the scenarios that used `run()` draw on a `Terminal` now. Before: the scenarios and the
build of the commit before KVIK-13. After: the new scenarios and build. Load average 5 to 6, 5 runs, alternating, 300
frames each, no errors. `widgets` and `list-1k` did not change, and they stay the same.

| Scenario | Build | draw p50 ms | draw p95 ms | render p50 ms | latency p95 ms | bytes p50 |
| --- | --- | --- | --- | --- | --- | --- |
| canvas | before | 1.781 (1.753–1.909) | 2.379 (1.996–4.752) | 0.160 (0.158–0.173) | 2.612 (2.185–5.248) | 52,741 |
| canvas | after | 1.779 (1.672–1.853) | 2.787 (1.728–3.745) | 0.168 (0.160–0.175) | 3.193 (1.895–4.037) | 52,741 |
| list | before | 0.158 (0.150–0.168) | 0.205 (0.154–0.250) | 0.049 (0.045–0.051) | 0.287 (0.215–0.329) | 9,347 |
| list | after | 0.866 (0.849–0.906) | 1.235 (0.957–1.737) | 0.051 (0.049–0.052) | 1.312 (1.022–1.841) | 9,308 |
| markdown | before | 0.268 (0.263–0.284) | 0.304 (0.282–0.500) | 0.038 (0.038–0.041) | 0.364 (0.341–0.686) | 5,265 |
| markdown | after | 0.174 (0.166–0.181) | 0.193 (0.184–0.535) | 0.034 (0.033–0.035) | 0.243 (0.229–0.646) | 3,900 |
| editor | before | 0.046 (0.043–0.050) | 0.074 (0.053–0.105) | 0.021 (0.021–0.022) | 0.204 (0.192–0.277) | 51 |
| editor | after | 0.023 (0.021–0.024) | 0.032 (0.025–0.065) | 0.021 (0.021–0.021) | 0.066 (0.058–0.143) | 38 |
| resize | before | 4.763 (4.641–5.513) | 8.090 (5.612–9.764) | 0.042 (0.041–0.044) | 8.146 (5.680–9.825) | 13,941 |
| resize | after | 0.830 (0.803–0.894) | 1.198 (0.824–2.434) | 0.043 (0.041–0.045) | 1.416 (0.882–2.637) | 13,941 |
| widgets | before | 0.285 (0.268–0.299) | 0.320 (0.277–1.004) | 0.050 (0.048–0.054) | 0.383 (0.338–1.100) | 7,262 |
| widgets | after | 0.281 (0.267–0.294) | 0.321 (0.275–0.597) | 0.051 (0.048–0.054) | 0.388 (0.333–0.716) | 7,262 |
| list-1k | before | 0.044 (0.039–0.044) | 0.049 (0.047–0.081) | 0.029 (0.027–0.029) | 0.091 (0.087–0.141) | 2,076 |
| list-1k | after | 0.043 (0.038–0.045) | 0.050 (0.042–0.106) | 0.028 (0.027–0.030) | 0.091 (0.082–0.182) | 2,076 |

- `list` costs more: the `text` element wraps all 1,000 lines at each frame, where `ScrollList` kept the rows of each
  item for its width. It stays at a sixth of the budget. `resize` costs a sixth of before: Rust wraps the whole text
  faster than `ScrollList` laid out each item in JavaScript.
- `markdown` and `editor` draw less: no view tree, no scene, and no widget registry between the key and the draw. The
  bytes differ because the screens differ (one `Markdown` instead of one for each block; no label row in the editor).
- Then the canvas called the natives itself, with no wrapper module and no closures between a draw and the grid:
  `canvas` draw p50 1.859 → 1.616 ms, `markdown` 0.445 → 0.380 ms (9 runs, alternating, load average 17), and the
  rest the same within the noise.

### Styles read in Rust (KVIK-30, 2026-12-05)

Rust reads each style of a draw itself, with no callback into the JavaScript and no cache: a `Style`, or a list of
them. Before: c0947768. Load average 4 to 8, 7 runs, alternating, 300 frames each, no errors.

| Scenario | Build | draw p50 ms | draw p95 ms | latency p95 ms | bytes p50 |
| --- | --- | --- | --- | --- | --- |
| canvas | before | 1.554 (1.490–1.606) | 1.812 (1.531–1.889) | 2.030 (1.718–2.108) | 52,741 |
| canvas | after | 1.435 (1.419–1.572) | 1.742 (1.621–2.216) | 1.980 (1.895–2.489) | 52,741 |
| list | before | 0.807 (0.805–0.845) | 0.851 (0.824–0.947) | 0.912 (0.881–1.012) | 9,308 |
| list | after | 0.806 (0.803–0.854) | 0.849 (0.827–0.962) | 0.916 (0.888–1.032) | 9,308 |
| markdown | before | 0.143 (0.142–0.151) | 0.156 (0.154–0.170) | 0.201 (0.198–0.219) | 3,900 |
| markdown | after | 0.138 (0.137–0.151) | 0.153 (0.149–0.207) | 0.198 (0.191–0.261) | 3,900 |
| editor | before | 0.024 (0.021–0.025) | 0.030 (0.029–0.032) | 0.062 (0.059–0.069) | 38 |
| editor | after | 0.023 (0.022–0.023) | 0.029 (0.028–0.034) | 0.061 (0.060–0.106) | 38 |
| widgets | before | 0.279 (0.269–0.292) | 0.307 (0.281–0.709) | 0.374 (0.341–0.889) | 7,262 |
| widgets | after | 0.276 (0.265–0.288) | 0.305 (0.277–0.644) | 0.372 (0.337–0.787) | 7,262 |
| list-1k | before | 0.043 (0.043–0.043) | 0.046 (0.044–0.055) | 0.086 (0.083–0.098) | 2,076 |
| list-1k | after | 0.040 (0.039–0.041) | 0.042 (0.042–0.079) | 0.083 (0.080–0.171) | 2,076 |

Reading a style object field by field costs no more than the caches did: `canvas`, one style for each word, is 8%
faster; the rest is the same.

## The start of `kvik <file>`

A release build of `kvik-cli` (7.9 MB), a warm strip cache, 20 runs each, from a Python loop that checks the exit
code and the output.

| Script | median ms | range ms |
| --- | --- | --- |
| `console.log("hello")` | 4.3 | 4.0–4.6 |
| imports `kvik:tui` and `node:fs` | 5.6 | 5.0–6.9 |

## The hot paths of the engine

`benchmarks/engine/` times the paths that a change of the engine moves, inside each script, with `performance.now()`:
the cost of a native call (`calls`), strings that cross into Rust and back (`strings`), sync and async files
(`fs-sync`, `fs-async`), promise jobs and timers (`jobs`), and pure JavaScript with no native call (`compute`). Each
script prints `<case> <ms>` lines, and Node runs the same scripts as the reference. The runner runs each script 5
times on each binary, alternating, and prints the median and the range.

```sh
mise run bench-engine
KVIK=target/release/kvik KVIK_BEFORE=/path/to/old/kvik mise exec node@26.10.0 -- node benchmarks/engine/run.mjs --runs 5
mise exec node@26.10.0 -- node benchmarks/engine/run.mjs --filter strings
```

### Baseline on rquickjs (8e255e75, 2026-12-05)

The last kvik on rquickjs, before the switch to kvik-engine (KVIK-32). Apple arm64, 8 cores, load average 8 to 14
(other builds ran). Release profile, Node 26.10.0, 5 runs of each script, alternating. Median (range).

| case | kvik ms | node ms |
| --- | --- | --- |
| calls/encode-empty x3M | 816 (793–849) | 394 (377–418) |
| calls/performance-now x3M | 286 (271–314) | 73 (69–74) |
| compute/json-regex-map | 652 (647–715) | 224 (209–251) |
| fs-async/stat-sequential x50k | 768 (731–856) | 582 (556–624) |
| fs-async/stat-parallel 10x5000 | 609 (502–669) | 160 (142–178) |
| fs-sync/statSync x200k | 560 (547–569) | 226 (199–232) |
| fs-sync/existsSync-missing x200k | 329 (325–343) | 104 (95–118) |
| fs-sync/readFileSync-utf8 x50k | 743 (729–783) | 582 (555–608) |
| jobs/await x1M | 302 (288–309) | 25 (23–27) |
| jobs/then-chain x300k | 200 (190–209) | 37 (35–38) |
| jobs/timers-at-once x10k | 16 (15–16) | 6 (5–7) |
| strings/encode-decode-1.2MB x200 | 903 (849–942) | 155 (145–162) |
| strings/encode-short x300k | 111 (102–119) | 58 (56–60) |
| strings/buffer-1.2MB x200 | 882 (877–952) | 149 (140–162) |

What profiling found behind the gaps (macOS `sample`, KVIK-32): a second UTF-8 check of each string in rquickjs is 43%
of `strings`; rquickjs frames are 15% of a native call; `fs-async` waits on the thread hand-off of tokio
`spawn_blocking`; `existsSync` of a missing file builds a full `Error` with its stack; `compute` is the same in kvik
and in the plain QuickJS-NG command line, so its gap is the interpreter.

### After the switch to kvik-engine (KVIK-32, 2026-12-06)

The same scripts on the first kvik on kvik-engine, against the baseline binary of 8e255e75. Apple arm64, 8 cores, load
average 4 to 6. Release profile, Node 26.10.0, 5 runs of each script, alternating the three binaries. Median (range).

| case | before ms | after ms | node ms | after / before |
| --- | --- | --- | --- | --- |
| calls/encode-empty x3M | 772 (770–790) | 627 (623–636) | 366 (365–367) | 0.81× |
| calls/performance-now x3M | 259 (257–264) | 205 (201–222) | 68 (67–71) | 0.79× |
| compute/json-regex-map | 640 (631–659) | 588 (578–594) | 210 (207–220) | 0.92× |
| fs-async/stat-sequential x50k | 769 (697–775) | 761 (751–789) | 521 (487–538) | 0.99× |
| fs-async/stat-parallel 10x5000 | 608 (517–624) | 648 (618–698) | 161 (143–187) | 1.07× |
| fs-sync/statSync x200k | 549 (535–557) | 507 (506–511) | 199 (194–215) | 0.92× |
| fs-sync/existsSync-missing x200k | 328 (327–339) | 302 (294–316) | 94 (91–101) | 0.92× |
| fs-sync/readFileSync-utf8 x50k | 741 (710–768) | 708 (695–717) | 527 (522–541) | 0.96× |
| jobs/await x1M | 290 (286–299) | 269 (268–271) | 24 (24–24) | 0.93× |
| jobs/then-chain x300k | 200 (191–213) | 205 (204–223) | 35 (35–38) | 1.02× |
| jobs/timers-at-once x10k | 15 (15–15) | 12 (12–13) | 6 (5–6) | 0.84× |
| strings/encode-decode-1.2MB x200 | 861 (851–871) | 763 (747–765) | 144 (144–145) | 0.89× |
| strings/encode-short x300k | 102 (101–104) | 83 (81–86) | 55 (54–57) | 0.82× |
| strings/buffer-1.2MB x200 | 852 (847–877) | 752 (744–774) | 139 (139–141) | 0.88× |

Native calls are 19 to 21% faster, and strings 11 to 18%: no class object around each native function, and one UTF-8
pass for each string. The jobs stay the same, as the engine runs them. `fs-async/stat-parallel` is 7% slower with
overlapping ranges: its futures now settle through the event loop as macrotasks, where rquickjs resolved them inside its
own poll.

### After the deletion pass (KVIK-32, 2026-12-06)

After the review round that cut the engine and the natives to what kvik uses (commits 91bdf5aa to 799d028f), against
the same baseline binary of 8e255e75. Apple arm64, release profile, Node 26.10.0, 5 runs of each script, alternating.
Median (range).

| case | before ms | after ms | node ms | after / before |
| --- | --- | --- | --- | --- |
| calls/encode-empty x3M | 783 (780–787) | 640 (621–682) | 370 (369–376) | 0.82× |
| calls/performance-now x3M | 267 (260–272) | 210 (202–212) | 68 (68–71) | 0.79× |
| compute/json-regex-map | 633 (627–645) | 580 (571–587) | 207 (203–211) | 0.92× |
| fs-async/stat-sequential x50k | 754 (703–764) | 641 (593–648) | 510 (461–511) | 0.85× |
| fs-async/stat-parallel 10x5000 | 634 (554–678) | 541 (529–563) | 163 (161–166) | 0.85× |
| fs-sync/statSync x200k | 543 (540–567) | 398 (395–406) | 199 (196–214) | 0.73× |
| fs-sync/existsSync-missing x200k | 327 (325–329) | 280 (276–286) | 92 (92–99) | 0.86× |
| fs-sync/readFileSync-utf8 x50k | 731 (707–755) | 699 (689–720) | 529 (525–556) | 0.96× |
| jobs/await x1M | 287 (286–292) | 270 (268–274) | 24 (23–25) | 0.94× |
| jobs/then-chain x300k | 192 (190–195) | 205 (202–207) | 35 (35–35) | 1.07× |
| jobs/timers-at-once x10k | 15 (14–15) | 12 (12–12) | 5 (5–6) | 0.82× |
| strings/encode-decode-1.2MB x200 | 858 (849–866) | 742 (729–755) | 145 (144–146) | 0.87× |
| strings/encode-short x300k | 101 (101–108) | 83 (82–87) | 55 (54–56) | 0.82× |
| strings/buffer-1.2MB x200 | 858 (850–865) | 742 (731–804) | 140 (139–140) | 0.86× |

The flat stat facts make `statSync` 27% faster than the baseline, and the async stats 15%. `jobs/then-chain` is 7%
slower, with ranges that do not overlap; the jobs run inside QuickJS, so its cause is open.

### Blocking work sent straight to the loop (KVIK-33, 2026-12-07)

A `Completion` can be sent from any thread, so the blocking thread of an async file call completes its promise
itself: no local task waits on the join of `spawn_blocking`. Against the binary of 3a857c72. Apple arm64, load
average 4 to 5, release profile, Node 26.10.0, 7 runs, alternating. Median (range).

| case | before ms | after ms | node ms | after / before |
| --- | --- | --- | --- | --- |
| fs-async/stat-sequential x50k | 663 (646–716) | 619 (615–630) | 505 (441–522) | 0.93× |
| fs-async/stat-parallel 10x5000 | 541 (533–606) | 377 (356–422) | 168 (140–201) | 0.70× |

### A queue with 4 runners for blocking work (KVIK-33, 2026-12-07)

A profile of `stat-parallel` showed half of the engine thread in tokio's `spawn_blocking`: the lock of its pool, shared
with about 100 threads, and a thread wake for each job. The blocking work now waits in one queue of the runtime that
at most 4 blocking tasks drain, as the threads of libuv. The first job of a turn starts at once, and the later ones
start when the turn ends, so a burst pays the lock and the wake once per runner. Against the binary of c54f7225. Apple
arm64, load average 7 to 8, release profile, Node 26.10.0, 9 runs, alternating. Median (range).

| case | before ms | after ms | node ms | after / before |
| --- | --- | --- | --- | --- |
| fs-async/stat-sequential x50k | 615 (599–627) | 627 (622–657) | 509 (491–516) | 1.02× |
| fs-async/stat-parallel 10x5000 | 374 (357–390) | 207 (204–218) | 163 (144–180) | 0.55× |

A burst of 40x5000 stats runs on 6 threads in place of 114, with 0.4 s of system time in place of 2.7 s. The engine
thread is now busy for the whole burst, almost all of it in the promise jobs of QuickJS. `stat-sequential` waits on
the two hand-offs between threads of each call, as Node does.

### Node errors made by the natives (2026-12-07)

The natives of `node:fs` throw and reject with the `Error` of Node itself, so a call of `node:fs/promises` runs no
JavaScript layer that turns a record into an error: no `systemAsync` and no async wrapper. `existsSync` asks a native
that gives a boolean, in place of catching the error of `access`. Against the binary of 176c2a3c. Apple arm64, load
average 5 to 6, release profile, Node 26.10.0, 9 runs, alternating. Median (range).

| case | before ms | after ms | node ms | after / before |
| --- | --- | --- | --- | --- |
| fs-async/stat-sequential x50k | 704 (699–718) | 610 (564–645) | 507 (425–516) | 0.87× |
| fs-async/stat-parallel 10x5000 | 208 (205–222) | 147 (145–159) | 164 (141–169) | 0.71× |
| fs-sync/statSync x200k | 399 (392–412) | 403 (393–416) | 200 (195–212) | 1.01× |
| fs-sync/existsSync-missing x200k | 279 (273–292) | 102 (100–105) | 93 (92–106) | 0.37× |
| fs-sync/readFileSync-utf8 x50k | 710 (695–781) | 698 (685–739) | 531 (525–557) | 0.98× |

### Text decoded from the bytes of the array (KVIK-32, 2026-12-08)

The close-out check of KVIK-32 found `readFileSync(path, "utf8")` slower than on rquickjs: `decodeText` copied the
bytes out of the `Uint8Array`, built a Rust `String`, and QuickJS built its string from that, about 4 MB of copies for
a 1.35 MB file. Now `Uint8Array::to_utf8_string` validates the bytes in place and QuickJS builds the string from them;
invalid or incomplete UTF-8 keeps the copying path. Release, Apple arm64, load average 3 to 8, hyperfine 2, 5 rounds
that alternate the binaries, 10 runs each, 2 warmups. Median of the round medians (range). No errors.

| case | rquickjs 8e255e75 | 799d028f (switch) | this change | peak MB rquickjs / switch / this |
| --- | --- | --- | --- | --- |
| `readFileSync` of 1.35 MB, `"utf8"`, x50 | 13.8 (13.5–15.8) | 16.4 (15.9–17.5) | 11.5 (11.1–12.2) | 9.5 / 13.2 / 8.3 |
| `TextDecoder.decode` of 1.35 MB, x50 | 13.0 (12.9–13.5) | – | 11.3 (11.2–12.4) | 9.2 / – / 9.2 |
| `readFileSync` of 1.35 MB as bytes, x50 | 6.6 (6.6–6.9) | – | 7.0 (7.0–7.1) | 6.8 / – / 6.9 |
| hello | 3.6 (3.6–3.6) | 3.4 (3.4–3.4) | 4.0 (3.9–4.4) | 5.0 / 4.6 / 5.1 |

The bytes-only read and the hello are 0.4 ms slower than at the switch: that is the start of the Node modules added
since (KVIK-24, KVIK-25), not the engine. The switch itself: JSON 10k objects 313.6 → 306.7 ms, CPU mix 157.8 → 142.0
ms, against rquickjs, with the same method.

### A start that loads only what the program uses (2026-12-08)

The modules of Node (KVIK-24, KVIK-25) made `kvik <file>` load 25 built-in modules, about 220 KB of source, before the
first line of a program: URL, streams, fetch, `Buffer`, `process` with `node:events`, and the inspector. Now `URL`,
the streams, the event classes, `TextEncoder`/`TextDecoder`, `fetch`, `Headers`, `Request`, `Response`, `Buffer`, and
`process` are accessors that load their module at the first use and then become the plain global (`process` and
`Buffer` are accessors in Node too); the inspector loads at the first object that `console` formats; the process module
loads at the first use of `process` or at the first fault, which the host gives to it; the stack header of `Error` is
baked bytecode instead of source that QuickJS parsed at each start. 10 modules, 29 KB, load at the start. Time before
the first line, inside the process: 1.35 ms → 0.43 ms.

Release, Apple arm64, load average 13 to 16, hyperfine 2, 5 rounds that alternate the binaries, 15 runs each, 3
warmups. Median of the round medians (range), wall ms. Before: 873cf576.

| script | before ms | after ms | after / before | peak MB before / after |
| --- | --- | --- | --- | --- |
| empty | 4.38 (4.26–5.20) | 3.00 (2.92–9.01) | 0.68× | 5.2 / 4.2 |
| `console.log("hello")` | 4.39 (4.28–11.89) | 3.00 (2.93–7.53) | 0.68× | 5.2 / 4.3 |
| `console.log` of an object, an array, a map | 4.45 (4.29–11.08) | 3.19 (3.12–3.62) | 0.72× | 5.2 / 4.5 |
| `URL`, `Buffer`, `process`, and `fetch` | 4.37 (4.25–4.58) | 4.50 (4.19–4.54) | 1.03× | 5.3 / 5.3 |
| `readFileSync` of 1.35 MB, `"utf8"`, x50 | 13.19 (12.53–14.73) | 12.64 (11.73–14.56) | 0.96× | 8.4 / 7.9 |

A program pays for the modules it uses, about as before. A second run at load average 10 gave the same picture
(hello 4.78 → 3.05 ms). What stays at the start: the engine (about 110 µs), `console` with its formatter, the timers,
and the four imports of the globals of the extensions.

## The examples of tui

`benchmarks/tui/run.py` runs the animated examples of the npm package tui (`tui@0.4.1`, installed into
`target/bench-tui`) in a terminal of 200×60 cells for 3 s after their first frame, on kvik, `KVIK_BEFORE`, and Node. It
prints the median frames and the median CPU seconds (user and system) of each, and the runs alternate between the
binaries.

```sh
KVIK_BEFORE=/path/to/kvik-of-main mise run bench-tui
mise exec node@26.10.0 -- python3 -I benchmarks/tui/run.py --runs 5 fireworks radar
```

An example draws at most 60 frames a second, 181 in a run. At the cap, the CPU seconds tell two runtimes apart, not the
frames. An earlier harness grew its buffer of the output by a copy at each read, so a runtime that wrote much waited on
the harness: frame counts of the tui examples before 2026-12-11 measure the harness, not kvik.

### Baseline of 2026-12-11 (373bddc5)

Apple arm64, release profile, 3 runs, Node 26.10.0. Median frames, and median CPU seconds (range of the runs).

| Example | kvik frames | kvik CPU s | Node frames | Node CPU s |
| --- | --- | --- | --- | --- |
| fluid | 181 | 2.14 (2.13–2.20) | 180 | 1.67 (1.63–1.67) |
| ink | 173 | 1.52 (1.50–1.53) | 177 | 0.87 (0.86–0.91) |
| earth | 180 | 2.74 (2.62–2.85) | 180 | 1.13 (1.11–1.16) |
| shader | 179 | 2.73 (2.71–2.77) | 108 | 2.92 (2.74–3.19) |
| koi | 181 | 1.49 (1.44–1.51) | 181 | 1.08 (1.08–1.18) |
| maze | 181 | 1.52 (1.45–1.55) | 181 | 1.27 (1.24–1.37) |
| radar | 118 | 1.68 (1.21–1.83) | 170 | 1.59 (1.31–1.71) |
| desktop | 181 | 0.67 (0.64–0.67) | 180 | 0.53 (0.51–0.66) |
| fireworks | 181 | 1.59 (1.58–1.74) | 181 | 0.89 (0.83–0.99) |

radar is below the cap on kvik: its `noise` makes a closure, which keeps it in the interpreter (KVIK-98). shader is
below the cap on Node.

### Where the time goes (9a6f0b38, 2026-12-12)

Apple arm64, release profile, 2 runs, Node 26.10.0. Median frames, median CPU seconds, and the share of the work in
compiled code (`--jit-report`, 4 s).

| Example | kvik frames | kvik CPU s | Node frames | Node CPU s | compiled |
| --- | --- | --- | --- | --- | --- |
| fluid | 180 | 1.77 | 181 | 1.55 | 100% |
| ink | 175 | 1.46 | 177 | 1.46 | 99% |
| earth | 180 | 2.26 | 180 | 1.53 | 96% |
| shader | 181 | 2.30 | 142 | 3.15 | 100% |
| koi | 181 | 1.40 | 181 | 1.55 | 98% |
| maze | 181 | 1.37 | 181 | 1.50 | 98% |
| radar | 169 | 1.67 | 180 | 1.55 | 91% |
| desktop | 181 | 1.35 | 181 | 1.39 | 98% |
| fireworks | 180 | 1.49 | 181 | 1.33 | 90% |

Each example runs 90% or more of its work in compiled code, so the gap to Node is no longer what the JIT leaves out.
`sample` of a build with symbols (busy samples of earth, fluid, radar, fireworks) shows where the time goes:

- libm, 14 to 40%: `%` calls `fmod` and `**` calls `pow` in compiled code. `i % 7` takes 103 ms for 5 million
  iterations, against 94 ms in the interpreter, which has a path for two ints, and 5 ms on Node; `x ** 2` takes 43 ms
  against 5 ms. V8 lowers `%` of two int32 values to an integer remainder (`VisitSpeculativeNumberModulus` in
  `src/compiler/simplified-lowering.cc`), and makes `x ** 2` a multiplication only because its runtime `pow` does the
  same (v8 commit cc4e1a66, chromium:382310350): on macOS `pow(x, 2)` differs from `x * x` for 0.135% of random
  doubles.
- The entries from the interpreter, 15 to 21% (`JS_CallInternal` and the guards of `kj_enter`): radar's `noise` makes
  a closure, so the loops around it enter compiled code and leave it again at each call.
- `write`: the terminal. kvik writes the bytes that Node writes (fireworks: 53.2 MB against 52.7 MB in 4 s).

### Closures that the JIT inlines (KVIK-98, 2026-12-12)

radar's `noise` makes a closure and calls it six times; it runs at the start and at each resize (the rag texture and
the survey of the ground). The same work alone, for 200x120 pixels (`noise` with its closure): kvik 219-238 ms before,
39 ms after on an idle machine (the same code with the closure written as a top-level function: 60 ms before; Node:
24 ms). radar runs 94% of its work in compiled code, from 91%.

## kvik, Node, and Bun

`mise run bench-runtimes` compares the three runtimes on the work of a CLI. It builds a release kvik, pins Node and Bun
with mise, and runs `benchmarks/runtimes/run.ts` on kvik. Each case is one script that each runtime runs as it is, and
the three runtimes must print the same output; hyperfine 2 gives the median of 20 runs (3 warmups) of the wall time, the
CPU time, and the peak memory. The fetch cases call a local Node server, so the network adds no noise. The runs work in
`target/bench-runtimes`: in the temporary folder of macOS (10,000 entries) Bun reads the folders above it, and its start
doubles.

### File streams (KVIK-26, 2026-12-12)

kvik 0.1.0-dev at 2deaf457 with `fs.createReadStream` and `fs.createWriteStream`, node v26.10.0, bun 1.4.4, macOS
arm64, 8 cores, load average 5 to 9 (another build ran). Wall ms / CPU ms / peak MB.

| Case | kvik | Bun | Node |
| --- | --- | --- | --- |
| hello (JS) | 3.3 / 2.8 / 4.5 | 6.3 / 5.3 / 9.3 | 32.0 / 31.1 / 50.2 |
| hello (TS) | 3.4 / 2.9 / 4.5 | 6.5 / 5.5 / 9.4 | 66.0 / 70.4 / 75.0 |
| read a 1 MB file x50 | 16.5 / 15.7 / 9.5 | 21.0 / 22.3 / 38.0 | 45.7 / 50.8 / 68.7 |
| streams: copy 32 MB, write 100k lines, read both | 215.6 / 217.3 / 74.9 | 1228.3 / 1590.5 / 100.7 | 112.7 / 156.2 / 145.7 |
| spawn a process x20 | 29.3 / 28.7 / 7.0 | 38.8 / 42.2 / 22.3 | 61.2 / 63.7 / 55.6 |
| fetch x100 (local HTTP) | 14.9 / 12.1 / 6.2 | 14.3 / 10.7 / 14.1 | 84.1 / 120.5 / 89.4 |
| JSON 10k objects x20 | 429.8 / 426.7 / 15.7 | 53.3 / 59.7 / 34.0 | 149.4 / 144.9 / 78.0 |
| CPU mix (fib, strings, Map, sort) | 163.6 / 161.8 / 42.2 | 71.6 / 91.1 / 74.5 | 124.9 / 127.8 / 104.9 |

- The streams case copies a 32 MB file with `pipeline`, writes 100,000 short lines with `drain`, and reads both files
  back. The large reads and the copy run as fast as Node (12 to 24 ms each); kvik spends its time on the short lines.
- `WriteStream` writes the chunks that wait behind a write as one (`_writev`, as Node): without it the 100,000 lines
  took 2.6 to 3.1 s, one native write each; with it, 155 to 168 ms.
- What is left is the cost of `node:stream` and `Buffer` in the interpreter: 100,000 writes to a `Writable` that does
  no I/O take 130 ms against 23 ms on Node. Half of it is `Buffer.from(string)`: `TextEncoder.encode` is as fast as
  Node, but a subclass of `Uint8Array` costs 3 times a `Uint8Array` to construct (27 ms against 10 ms for 100,000).
- The other cases match the entry of 2026-12-08 within the noise of the load.

### After the move to `node:*` (KVIK-22, 2026-12-08)

kvik 0.1.0-dev at 1f04fda0 (release, `strip = "symbols"`), node v26.10.0, bun 1.4.4, macOS arm64, 8 cores,
load average 3.2 to 3.6. Wall ms / CPU ms / peak MB.

| Case | kvik | Bun | Node |
| --- | --- | --- | --- |
| hello (JS) | 3.5 / 3.1 / 5.0 | 5.7 / 4.8 / 9.3 | 28.0 / 27.6 / 50.1 |
| hello (TS) | 2.9 / 2.4 / 4.3 | 5.1 / 4.3 / 9.4 | 47.3 / 55.1 / 75.0 |
| read a 1 MB file x50 | 13.8 / 13.1 / 8.3 | 17.5 / 18.0 / 38.0 | 41.8 / 46.3 / 71.8 |
| spawn a process x20 | 26.6 / 25.6 / 6.6 | 34.5 / 37.0 / 22.2 | 53.5 / 55.8 / 55.9 |
| fetch x100 (local HTTP) | 13.4 / 11.0 / 5.8 | 10.8 / 8.4 / 14.1 | 74.5 / 107.1 / 89.3 |
| JSON 10k objects x20 | 413.1 / 411.6 / 16.4 | 46.1 / 49.1 / 33.5 | 92.5 / 94.6 / 77.1 |
| CPU mix (fib, strings, Map, sort) | 144.7 / 143.7 / 42.1 | 55.7 / 69.3 / 74.1 | 102.1 / 104.9 / 104.9 |

| Size MB | kvik | Bun | Node |
| --- | --- | --- | --- |
| Runtime binary | 7.4 | 84.6 | 140.1 |
| Compiled hello | 7.4 | 85.0 | - |

- kvik still starts first and with the least memory. A `.ts` or `.mjs` hello takes 2.9 ms (3.2 ms on 2026-12-04, before
  the lazy start). A `.js` hello takes 0.6 ms and 0.7 MB more: with no `"type"` in a `package.json` and no ES module
  syntax, it runs as CommonJS, as in Node, and the start loads `kvik:internal/commonjs`.
- Files and processes now run through `node:fs` and `node:child_process`, the scripts that Node runs. kvik stays ahead
  of Bun and Node; a spawn takes 26.6 ms for 20, against 31.7 ms with the `Command` of the old `kvik:process`.
- JSON measures 303 ms or 413 ms, by the size of the environment: the count of instructions is 6.2 or 8.1 billion,
  so the stack address picks a path in QuickJS-NG. About one environment size in 128 (an 8-byte window in each 1 KB)
  gives the fast path; 413 ms is the usual one, and the 303 ms of 2026-12-04 was the fast window. The other cases do
  not move. Compare JSON runs only with the instruction counts of hyperfine.
- Pure computation is still the cost of an interpreter: 1.4 to 9 times slower than the JITs of V8 and
  JavaScriptCore, with the least memory.

### Release profile (2026-12-04)

`opt-level = "s"` gives a 5.3 MB binary, but QuickJS then runs JavaScript 11% slower (CPU mix 163 ms against 147 ms).
With QuickJS (`rquickjs-sys`, C) kept at `opt-level = 3`, the binary is 5.6 MB at the full JavaScript speed, but the
Rust layout of `kvik:tui` is 20 to 35% slower (canvas draw 1.73 to 2.12 ms, render 0.16 to 0.22 ms, at 200x60). Fat
LTO optimizes all Rust code at one level, so an `opt-level` for the dependencies alone does not hold (7.7 MB). Speed
comes first, so the profile only strips the symbols: 8.4 MB to 7.4 MB, at no cost.
