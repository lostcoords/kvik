/** Benchmark scenario: a `text` element of 1,000 lines that wrap to one to three rows. The down key scrolls by one row. */

import { Terminal, text } from "kvik:tui";

const lines: string[] = [];
for (let index = 0; index < 1000; index += 1) {
  const length = 40 + ((index * 37) % 300);
  lines.push(`${index}: ${"lorem ipsum dolor sit amet ".repeat(12).slice(0, length)}`);
}
const content = lines.join("\n");
let scroll = 0;

const terminal = await Terminal.open({
  onKey(event) {
    if (event.key !== "ArrowDown") return;
    scroll += 1;
    terminal.requestFrame();
  },
  onDraw(canvas) {
    canvas.render(text(content, { scroll, style: { fg: "#c0c0c0" }, grow: 1 }));
  },
});
