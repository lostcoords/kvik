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

- `canvas.ts`: a full screen of styled words with `canvas.text`, and no widget. Each key moves every row.
- `list.ts`: a `ScrollList` of 1,000 wrapped items. Each key scrolls one row.
- `markdown.ts`: 400 Markdown blocks (headings, paragraphs, lists, code, quotes) in a `ScrollList`. Each key scrolls one
  row.
- `transcript.ts`: a chat transcript in a `TextView`, as in the yuke chat: 300 Markdown messages, each with a label.
  Each key scrolls one row.
- `editor.ts`: a multiline `TextEditor` that fills the screen. Run it with `--input type`.
- `resize.ts`: the list of `list.ts`. Run it with `--input resize`, so each frame lays out every item at a new width.
- `widgets.ts`: the first helpers on a `Terminal`: a `Layout` of three `Block`s and a `Paragraph` of 200 lines that
  wraps at each frame. Each key scrolls one row. `kvik run` runs it as a demo, and `q` quits.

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

## The start of `kvik run`

A release build of `kvik-cli` (7.9 MB), a warm strip cache, 20 runs each, from a Python loop that checks the exit
code and the output.

| Script | median ms | range ms |
| --- | --- | --- |
| `console.log("hello")` | 4.3 | 4.0–4.6 |
| imports `kvik:tui` and `kvik:fs` | 5.6 | 5.0–6.9 |
