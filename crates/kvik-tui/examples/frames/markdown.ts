/**
 * Benchmark scenario: a long Markdown document, its rows kept for each width and the shown ones drawn by a `paint`
 * element. The down key scrolls by one row.
 */

import { Markdown, paint, Terminal } from "kvik:tui";

const parts: string[] = [];
for (let section = 0; section < 80; section += 1) {
  parts.push(`## Section ${section}`);
  parts.push(`Some **bold** text, some *italic* text, and \`code\` in a paragraph that wraps over the width of the screen. `.repeat(3));
  parts.push(`- a list item with a [link](https://example.com/${section})\n- a second item\n- a third item`);
  parts.push("```ts\nconst value = compute(section);\nconsole.log(value);\n```");
  parts.push(`> a quote of section ${section}`);
}

const markdown = new Markdown(parts.join("\n\n"));
let rows = markdown.rows(0);
let width = 0;
let scroll = 0;

const terminal = await Terminal.open({
  onKey(event) {
    if (event.key !== "ArrowDown") return;
    scroll += 1;
    terminal.requestFrame();
  },
  onDraw(canvas) {
    canvas.render(
      paint(
        (area) => {
          if (area.width !== width) {
            width = area.width;
            rows = markdown.rows(width);
          }
          for (let line = 0; line < area.height && scroll + line < rows.length; line += 1) {
            let column = 0;
            for (const segment of (rows[scroll + line] as (typeof rows)[number]).segments) {
              column = area.text(column, line, segment.text, segment.style);
            }
          }
        },
        { grow: 1 },
      ),
    );
  },
});
