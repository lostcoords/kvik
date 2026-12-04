/** The code of the public module `kvik:tui`. Its declaration is `types/tui.d.ts`, and the check at the end compares the two. */

import { Layout } from "kvik:internal/tui/areas";
import { Block, Paragraph } from "kvik:internal/tui/block";
import { startCore } from "kvik:internal/tui/boot";
import { DEFAULT_THEME } from "kvik:internal/tui/default-theme";
import { TextEditor } from "kvik:internal/tui/editor";
import { fuzzyMatch } from "kvik:internal/tui/fuzzy";
import { parseKeys, strokeOf } from "kvik:internal/tui/keys";
import { stack } from "kvik:internal/tui/layout";
import { Markdown } from "kvik:internal/tui/markdown";
import { Picker } from "kvik:internal/tui/picker";
import { ScrollList } from "kvik:internal/tui/scroll";
import { SPINNER_INTERVAL, spinner } from "kvik:internal/tui/spinner";
import { createSurface } from "kvik:internal/tui/surface";
import { Terminal } from "kvik:internal/tui/terminal";
import { fit, graphemes, measure, truncate, wrap as wrapPacked } from "kvik:internal/tui/text";
import { TextView } from "kvik:internal/tui/text-view";
import type { Tui, WrappedRow } from "kvik:tui";

export {
  Block,
  fit,
  fuzzyMatch,
  graphemes,
  Layout,
  Markdown,
  measure,
  Paragraph,
  Picker,
  parseKeys,
  ScrollList,
  SPINNER_INTERVAL,
  spinner,
  stack,
  strokeOf,
  Terminal,
  TextEditor,
  TextView,
  truncate,
};

export function wrap(text: string, width: number, head?: number): WrappedRow[] {
  const packed = wrapPacked(text, width, head);
  const rows: WrappedRow[] = [];
  for (let at = 0; at < packed.length; at += 3) {
    rows.push({ start: packed[at] as number, end: packed[at + 1] as number, soft: packed[at + 2] === 1 });
  }
  return rows;
}

/** Start the terminal interface of the program, and give its `Tui`. See `run` of `types/tui.d.ts`. */
export function run(): Tui {
  const core = startCore({ defaultTheme: DEFAULT_THEME, readImage: async () => undefined, onHostValue: () => {} });
  return createSurface(core, "app", new AbortController().signal);
}
