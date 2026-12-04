/**
 * Benchmark scenario and demo of the first helpers: a `Terminal` with a `Layout` of three `Block`s and a scrolled
 * `Paragraph`. The down key scrolls the text by one row, and `q` quits. `kvik run` runs it too.
 */

import { Block, Layout, Paragraph, Terminal } from "kvik:tui";

const words = "kvik draws each frame from its state, and Rust wraps, measures, and writes the changed cells. ";
const text = Array.from({ length: 200 }, (_, line) => `${line}: ${words.repeat(1 + (line % 3))}`).join("\n");
let scroll = 0;

const header = new Block({ title: "kvik", border: "rounded", titleStyle: { bold: true } });
const side = new Block({ title: "Layout", padding: 1 });
const body = new Block({ title: "Paragraph", border: "rounded" });

const terminal = await Terminal.open({
  onKey(event) {
    if (event.key === "q") terminal.close();
    if (event.key === "ArrowDown") scroll += 1;
    terminal.requestFrame();
  },
  onResize() {
    terminal.requestFrame();
  },
  onDraw(canvas) {
    const [top, main, footer] = Layout.vertical([{ length: 3 }, { fill: 1 }, { length: 1 }]).split(canvas.area);
    const [left, right] = Layout.horizontal([{ percentage: 25 }, { fill: 1 }], { spacing: 1 }).split(main);

    header.draw(canvas, top);
    new Paragraph("Terminal, Layout, Block, and Paragraph", { align: "center" }).draw(canvas, header.inner(top));

    side.draw(canvas, left);
    new Paragraph(`size ${canvas.width}x${canvas.height}\nscroll ${scroll}`).draw(canvas, side.inner(left));

    body.draw(canvas, right);
    new Paragraph(text, { scroll }).draw(canvas, body.inner(right));

    new Paragraph("↓ scroll · q quit", { style: { dim: true } }).draw(canvas, footer);
  },
});
