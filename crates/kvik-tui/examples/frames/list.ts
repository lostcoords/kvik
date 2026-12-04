/** Benchmark scenario: a ScrollList of 1,000 items of one to three rows. The down key scrolls by one row. */

import { run, ScrollList, wrap } from "kvik:tui";

interface Item {
  readonly id: string;
  readonly text: string;
}

const items: Item[] = [];
for (let index = 0; index < 1000; index += 1) {
  const length = 40 + ((index * 37) % 300);
  items.push({ id: String(index), text: `${index}: ${"lorem ipsum dolor sit amet ".repeat(12).slice(0, length)}` });
}

const list = new ScrollList<Item>({
  items,
  id: (item) => item.id,
  render: (item, width) =>
    wrap(item.text, width).map((row) => ({
      segments: [{ text: item.text.slice(row.start, row.end), style: { fg: "#c0c0c0" } }],
      join: row.soft ? " " : "\n",
    })),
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
