/** Benchmark scenario: 1,000 items, the shown ones drawn on the canvas, one `canvas.text` for each row. Down scrolls. */

import { Terminal } from "kvik:tui";

const items = Array.from({ length: 1000 }, (_, index) => `item ${index}: ${"lorem ipsum ".repeat(1 + (index % 5))}`);
let top = 0;

const terminal = await Terminal.open({
  onKey(event) {
    if (event.key === "ArrowDown") top += 1;
    terminal.requestFrame();
  },
  onDraw(canvas) {
    for (let row = 0; row < canvas.height; row += 1) {
      const item = items[(top + row) % items.length] as string;
      canvas.text(0, row, item, row % 2 === 0 ? { fg: "#c0c0c0" } : undefined);
    }
  },
});
