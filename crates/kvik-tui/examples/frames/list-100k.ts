/** Benchmark scenario: a `list` of 100000 items with a `ListState`. The down key selects the next item. */

import { ListState, list, Terminal } from "kvik:tui";

const items = Array.from({ length: 100000 }, (_, index) => `item ${index}: ${"lorem ipsum ".repeat(1 + (index % 5))}`);
const state = new ListState(0);

const terminal = await Terminal.open({
  onKey(event) {
    if (state.handleKey(event)) terminal.requestFrame();
  },
  onDraw(canvas) {
    canvas.render(list(items, { state, grow: 1 }));
  },
});
