/** The code of the public module `kvik:tui`. Its declaration is `types/tui.d.ts`, and the check at the end compares the two. */

import {
  box,
  column,
  image,
  input,
  ListState,
  layers,
  list,
  paint,
  row,
  spacer,
  text,
  textarea,
} from "kvik:internal/tui/elements";
import { fuzzyMatch } from "kvik:internal/tui/fuzzy";
import { InputState, TextareaState } from "kvik:internal/tui/input";
import { Markdown } from "kvik:internal/tui/markdown";
import { SPINNER_INTERVAL, spinner } from "kvik:internal/tui/spinner";
import { Terminal } from "kvik:internal/tui/terminal";
import { fit, graphemes, measure, truncate, wrap as wrapPacked } from "kvik:internal/tui/text";
import type { WrappedRow } from "kvik:tui";

export {
  box,
  column,
  fit,
  fuzzyMatch,
  graphemes,
  InputState,
  image,
  input,
  ListState,
  layers,
  list,
  Markdown,
  measure,
  paint,
  row,
  SPINNER_INTERVAL,
  spacer,
  spinner,
  Terminal,
  TextareaState,
  text,
  textarea,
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
