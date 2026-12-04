/** Benchmark scenario: the 1,000 items of `items-canvas.ts` as 1,000 text elements in a column, as naive code writes it. */

import { column, drawTree, text } from "kvik:internal/tui/elements";
import { Terminal } from "kvik:tui";

const items = Array.from({ length: 1000 }, (_, index) => `item ${index}: ${"lorem ipsum ".repeat(1 + (index % 5))}`);
let top = 0;

const terminal = await Terminal.open({
  onKey(event) {
    if (event.key === "ArrowDown") top += 1;
    terminal.requestFrame();
  },
  onDraw() {
    const shown = items.slice(top % items.length).concat(items.slice(0, top % items.length));
    drawTree(
      column(
        shown.map((item, row) => text(item, { height: 1, wrap: false, style: row % 2 === 0 ? { fg: "#c0c0c0" } : {} })),
      ),
    );
  },
});
