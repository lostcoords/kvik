/** Benchmark scenario: typing in a `textarea` that fills the screen. Run it with `--input type`. */

import { Terminal, TextareaState, textarea } from "kvik:tui";

const state = new TextareaState();

const terminal = await Terminal.open({
  onKey(event) {
    if (state.handleKey(event)) terminal.requestFrame();
  },
  onDraw(canvas) {
    canvas.render(textarea(state, { grow: 1 }));
  },
});
