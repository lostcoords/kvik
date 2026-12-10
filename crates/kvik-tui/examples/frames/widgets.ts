/**
 * Benchmark scenario and demo of the element tree: a `Terminal` whose `onDraw` renders a column with a box, a row of
 * two boxes, and a footer. The down key scrolls the text by one row, and `q` quits. `kvik <file>` runs it too.
 */

import { box, column, row, Terminal, text } from "kvik:tui";

const words = "kvik draws each frame from its state, and Rust wraps, measures, and writes the changed cells. ";
const content = Array.from({ length: 200 }, (_, line) => `${line}: ${words.repeat(1 + (line % 3))}`).join("\n");
let scroll = 0;

const terminal = await Terminal.open({
  onKey(event) {
    if (event.key === "q") terminal.close();
    if (event.key === "ArrowDown") scroll += 1;
    terminal.requestFrame();
  },
  onDraw(canvas) {
    canvas.render(
      column([
        box(text("column, row, box, and text", { align: "center" }), {
          title: "kvik",
          borderStyle: "rounded",
          titleStyle: { bold: true },
        }),
        row(
          [
            box(text(`size ${canvas.width}x${canvas.height}\nscroll ${scroll}`), {
              title: "Layout",
              padding: 1,
              width: "25%",
            }),
            box(text(content, { scroll }), { title: "Text", borderStyle: "rounded", grow: 1 }),
          ],
          { gap: 1, grow: 1 },
        ),
        text("↓ scroll · q quit", { style: { dim: true } }),
      ]),
    );
  },
});
