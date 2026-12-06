/** The draw of a `list`, an `input`, and a `textarea` of `kvik:tui` on the canvas of their rect. */

import { termCursor } from "kvik:internal/tui/native";
import { graphemes, wrap } from "kvik:internal/tui/text";
import type { Canvas, CanvasStyle, InputElement, ListElement, Rect, Style, TextareaElement } from "kvik:tui";

/**
 * The styles of `base` with `over` on top.
 *
 * @param base The lower style.
 * @param over The style that wins per field.
 * @returns The list of both.
 */
function layered(base: CanvasStyle | undefined, over: CanvasStyle | undefined): readonly Style[] {
  return [base ?? [], over ?? []].flat();
}

/**
 * The first shown item of `length` items in `height` rows, moved so `selected` shows, as `ListState` of ratatui moves
 * its offset.
 *
 * @param length The count of items.
 * @param selected The selected item, already cut to the items, or -1.
 * @param offset The first shown item of the last render.
 * @param height The rows.
 * @returns The first shown item.
 */
function window(length: number, selected: number, offset: number, height: number): number {
  let first = Math.min(Math.max(0, offset), Math.max(0, length - Math.max(1, height)));
  if (selected < 0) return first;
  if (selected < first) first = selected;
  else if (height > 0 && selected >= first + height) first = selected + 1 - height;
  return first;
}

/**
 * Draw the shown items of `element`. Moves its state so the selected item shows, and gives the state the rows and the
 * count of items.
 *
 * @param element The list.
 * @param canvas The canvas of its rect.
 */
export function drawList(element: ListElement, canvas: Canvas): void {
  const state = element.state;
  const items = element.items;
  const height = canvas.height;
  const selected = items.length === 0 || state.selectedIndex < 0 ? -1 : Math.min(state.selectedIndex, items.length - 1);
  const first = items.length === 0 ? 0 : window(items.length, selected, state.scroll, height);
  state.selectedIndex = selected;
  state.scroll = first;
  state.height = height;
  state.length = items.length;

  for (let row = 0; row < Math.min(height, items.length - first); row++) {
    const item = items[first + row] as ListElement["items"][number];
    const text = typeof item === "string" ? item : item.text;
    const base = typeof item === "string" || item.style === undefined ? element.style : item.style;
    if (first + row === selected) {
      const style = layered(base, element.selectedStyle);
      canvas.fill(0, row, canvas.width, 1, style);
      canvas.text(0, row, text, style);
    } else {
      canvas.text(0, row, text, base);
    }
  }
}

/**
 * Draw `element`: its text or its placeholder, its selection, and with the focus its cursor. Moves the scroll of the
 * state so the caret shows, and gives the state the cells that show.
 *
 * @param element The input or the text area.
 * @param canvas The canvas of its rect.
 * @param rect The rect on the screen, for the cursor.
 */
export function drawInput(element: InputElement | TextareaElement, canvas: Canvas, rect: Rect): void {
  const state = element.state;
  const value = state.value;
  const multiline = element.kind === "textarea";
  const password = element.kind === "input" && element.type === "password";
  const start = Math.min(Math.max(0, state.selectionStart), value.length);
  const end = Math.min(Math.max(0, state.selectionEnd), value.length);
  const from = Math.min(start, end);
  const to = Math.max(start, end);
  const caret = state.selectionDirection === "backward" ? from : to;
  const glyphs = graphemes(value);

  /** The index in `glyphs` of the first grapheme that starts at `a` or after it. */
  const firstAt = (a: number): number => {
    let low = 0;
    let high = glyphs.length / 3;
    while (low < high) {
      const middle = (low + high) >>> 1;
      if ((glyphs[middle * 3] as number) < a) low = middle + 1;
      else high = middle;
    }
    return low * 3;
  };

  /** The cells of the graphemes from the offset `a` to before `b`. */
  const cellsBetween = (a: number, b: number): number => {
    let cells = 0;
    for (let at = firstAt(a); at < glyphs.length; at += 3) {
      if ((glyphs[at] as number) + (glyphs[at + 1] as number) > b) break;
      cells += password ? 1 : (glyphs[at + 2] as number);
    }
    return cells;
  };

  /** The text of the graphemes from the offset `a` to before `b`, without line ends. */
  const textBetween = (a: number, b: number): string => {
    let text = "";
    for (let at = firstAt(a); at < glyphs.length; at += 3) {
      const offset = glyphs[at] as number;
      const length = glyphs[at + 1] as number;
      if (offset + length > b) break;
      const glyph = value.slice(offset, offset + length);
      if (glyph !== "\n") text += password ? "•" : glyph;
    }
    return text;
  };

  const rows = multiline ? wrap(value, Math.max(1, canvas.width)) : Int32Array.of(0, value.length, 0);
  let caretRow = 0;
  for (let at = 0; at < rows.length; at += 3) if ((rows[at] as number) <= caret) caretRow = at / 3;
  const caretColumn = cellsBetween(rows[caretRow * 3] ?? 0, caret);
  let first = 0;
  let shift = 0;
  if (multiline) {
    first = rows.length === 0 ? 0 : window(rows.length / 3, caretRow, state.scroll, canvas.height);
    state.scroll = first;
  } else {
    shift = Math.min(Math.max(0, state.scroll), 0xff_ff);
    if (caretColumn < shift) shift = caretColumn;
    else if (canvas.width > 0 && caretColumn >= shift + canvas.width) shift = caretColumn + 1 - canvas.width;
    state.scroll = shift;
  }
  state.width = canvas.width;
  state.height = canvas.height;

  if (value === "" && element.placeholder !== undefined) {
    canvas.text(0, 0, element.placeholder, element.placeholderStyle);
  }
  const marked = layered(element.style, element.selectionStyle);
  const last = Math.min(rows.length / 3, first + canvas.height);
  for (let index = first; index < last; index++) {
    const rowStart = rows[index * 3] as number;
    const rowEnd = rows[index * 3 + 1] as number;
    canvas.text(-shift, index - first, textBetween(rowStart, rowEnd), element.style);
    const markedFrom = Math.max(from, rowStart);
    const markedTo = Math.min(to, rowEnd);
    if (markedFrom < markedTo) {
      const column = cellsBetween(rowStart, markedFrom) - shift;
      canvas.text(column, index - first, textBetween(markedFrom, markedTo), marked);
    }
  }
  if (element.focused && caretRow >= first && caretRow < first + canvas.height) {
    termCursor({
      column: rect.column + Math.max(0, caretColumn - shift),
      row: rect.row + caretRow - first,
      shape: "bar",
    });
  }
}
