/**
 * Benchmark scenario: a chat transcript in a `TextView`, as in the yuke chat: 300 messages of Markdown, each with a
 * label section and a text section. The down key scrolls by one row.
 */

import { Markdown, run, type TextItem, TextView } from "kvik:tui";

const items: TextItem[] = [];
for (let index = 0; index < 300; index += 1) {
  const markdown = new Markdown(
    `Message **${index}** with \`code\`, a [link](https://example.com/${index}), and text that wraps. `.repeat(1 + (index % 4)) +
      (index % 5 === 0 ? "\n\n```ts\nconst answer = 42;\nconsole.log(answer);\n```" : "") +
      (index % 3 === 0 ? "\n\n- first point\n- second point" : ""),
  );
  items.push({
    id: String(index),
    sections: [
      { id: "label", kind: "label", text: index % 2 === 0 ? "you" : "assistant" },
      { id: "text", kind: "text", text: markdown.source(), render: (width) => markdown.rows(width) },
    ],
  });
}

const view = new TextView({ document: { id: "transcript", items }, role: "transcript" });

const tui = run();
tui.setMain(() => ({
  layout: (size) => [{ view, rect: { column: 0, row: 0, width: size.width, height: size.height } }],
  draw: () => {},
  onKey: (event) => {
    if (event.code !== "down") return false;
    view.scroll.scrollBy(1);
    return true;
  },
}));
