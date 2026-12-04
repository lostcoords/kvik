/** Benchmark scenario: a long Markdown document in a ScrollList, one item for each block. The down key scrolls by one row. */

import { Markdown, run, ScrollList } from "kvik:tui";

const parts: string[] = [];
for (let section = 0; section < 80; section += 1) {
  parts.push(`## Section ${section}`);
  parts.push(`Some **bold** text, some *italic* text, and \`code\` in a paragraph that wraps over the width of the screen. `.repeat(3));
  parts.push(`- a list item with a [link](https://example.com/${section})\n- a second item\n- a third item`);
  parts.push("```ts\nconst value = compute(section);\nconsole.log(value);\n```");
  parts.push(`> a quote of section ${section}`);
}

interface Block {
  readonly id: string;
  readonly markdown: Markdown;
}

const blocks: Block[] = parts.map((text, index) => ({ id: String(index), markdown: new Markdown(text) }));
const list = new ScrollList<Block>({
  items: blocks,
  id: (block) => block.id,
  render: (block, width) => block.markdown.rows(width),
});

const tui = run();
tui.setMain(() => ({
  layout: (size) => [{ view: list, rect: { column: 0, row: 0, width: size.width, height: size.height } }],
  draw: () => {},
  onKey: (event) => {
    if (event.code !== "down") return false;
    list.scrollBy(1);
    return true;
  },
}));
