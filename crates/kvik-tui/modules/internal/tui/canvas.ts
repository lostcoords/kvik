/**
 * The canvas of a view: local cells over a screen origin, clipped to a clip rect.
 * A view uses a canvas during its draw call.
 */

import { ImageBitmap } from "kvik:internal/tui/image";
import { type TermStyle, termDrawTree } from "kvik:internal/tui/native";
import type { Canvas, CanvasStyle, Element, Rect, Segment } from "kvik:tui";

/** What a canvas writes to: the screen in absolute cells. */
export interface Screen {
  /** Write `text` clipped to the columns from `left` to before `right`, and return the column after the whole text. */
  readonly text: (column: number, row: number, text: string, style: TermStyle, left: number, right: number) => number;
  readonly fill: (column: number, row: number, width: number, height: number, style: TermStyle) => void;
  /** Write the image `id` in `columns` × `rows` cells, cut to `clip`: left, top, right, bottom. */
  readonly image: (
    column: number,
    row: number,
    id: number,
    columns: number,
    rows: number,
    clip: readonly [number, number, number, number],
  ) => void;
  /** The cell style of a style or of a list of styles: a later style wins per field. See `Styles.cell`. */
  readonly resolve: (style: CanvasStyle | undefined) => TermStyle;
}

/** The canvas of the screen rect `rect`, clipped to `clip`, both in absolute cells. `base` comes before each style. */
export function createCanvas(screen: Screen, rect: Rect, clip: Rect, base?: CanvasStyle): Canvas {
  return {
    width: rect.width,
    height: rect.height,
    area: { column: 0, row: 0, width: rect.width, height: rect.height },
    text(column: number, row: number, text: string, style?: CanvasStyle): number {
      const line = rect.row + row;
      const right = line >= clip.row && line < clip.row + clip.height ? clip.column + clip.width : clip.column;
      const cell = screen.resolve(layered(base, style));
      return screen.text(rect.column + column, line, text, cell, clip.column, right) - rect.column;
    },
    fill(column: number, row: number, width: number, height: number, style?: CanvasStyle): void {
      const shown = intersect(clip, { column: rect.column + column, row: rect.row + row, width, height });
      if (shown.width > 0 && shown.height > 0) {
        screen.fill(shown.column, shown.row, shown.width, shown.height, screen.resolve(layered(base, style)));
      }
    },
    drawImage(image, column: number, row: number, width: number, height: number): void {
      const id = image instanceof ImageBitmap ? image.id : undefined;
      if (id === undefined) return;
      const bounds = [clip.column, clip.row, clip.column + clip.width, clip.row + clip.height] as const;
      screen.image(rect.column + column, rect.row + row, id, width, height, bounds);
    },
    region(column: number, row: number, width: number, height: number): Canvas {
      const part = {
        column: rect.column + column,
        row: rect.row + row,
        width: Math.max(0, width),
        height: Math.max(0, height),
      };
      return createCanvas(screen, part, intersect(clip, part), base);
    },
    render(tree: Element): void {
      resolve(tree, screen, base);
      const shown = intersect(clip, rect);
      const canvases = termDrawTree(tree, shown.column, shown.row, shown.width, shown.height);
      for (const entry of canvases) {
        const part = { column: entry.column, row: entry.row, width: entry.width, height: entry.height };
        entry.draw(createCanvas(screen, part, part, base));
      }
    },
  };
}

/** `over` on top of `under`: a later style wins per field. */
export function layered(under: CanvasStyle | undefined, over: CanvasStyle | undefined): CanvasStyle | undefined {
  if (under === undefined || over === undefined) return over ?? under;
  return [under, over].flat() as CanvasStyle;
}

/**
 * Give each text and box of `tree` its cell style: its style over `base`, in the theme of `screen`, as `cell` and
 * `titleCell`, which Rust reads.
 *
 * @param tree The element tree.
 * @param screen The screen whose theme resolves the styles.
 * @param base The style below each style.
 */
function resolve(tree: Element, screen: Screen, base: CanvasStyle | undefined): void {
  const element = tree as Element & { cell?: TermStyle; titleCell?: TermStyle };
  switch (element.kind) {
    case "text":
      element.cell = screen.resolve(layered(base, element.style));
      return;
    case "box":
      element.cell = screen.resolve(layered(base, element.style));
      element.titleCell = screen.resolve(layered(layered(base, element.style), element.titleStyle));
      if (element.child !== undefined) resolve(element.child, screen, base);
      return;
    case "column":
    case "row":
      for (const child of element.children) resolve(child, screen, base);
      return;
    case "spacer":
    case "canvas":
      return;
  }
}

/** A run of display text with the styles that cover it. A mark with `wholeRows` also fills the rest of its row. */
export interface Mark {
  readonly from: number;
  readonly to: number;
  readonly style: CanvasStyle;
  readonly wholeRows: boolean;
}

/**
 * Draw one row from `segments` on the line `line`. The first segment starts at the display offset `start`. A segment
 * breaks only where a mark starts or ends.
 */
export function drawMarked(
  canvas: Canvas,
  line: number,
  segments: readonly Segment[],
  start: number,
  marks: readonly Mark[],
): void {
  const edges = marks.flatMap((mark) => [mark.from, mark.to]).sort((a, b) => a - b);
  let column = 0;
  let at = start;
  for (const segment of segments) {
    const end = at + segment.text.length;
    let from = at;
    for (const to of [...edges.filter((edge) => edge > at && edge < end), end]) {
      if (to === from) continue;
      let style = segment.style;
      for (const mark of marks) {
        if (mark.wholeRows || (mark.from <= from && mark.to >= to)) style = layered(style, mark.style);
      }
      column = canvas.text(column, line, segment.text.slice(from - at, to - at), style);
      from = to;
    }
    at = end;
  }
  const whole = marks.filter((mark) => mark.wholeRows).map((mark) => mark.style);
  if (whole.length > 0) canvas.fill(column, line, canvas.width - column, 1, whole.flat() as CanvasStyle);
}

/** The part of `a` inside `b`; an empty part has a width or a height of 0. */
export function intersect(a: Rect, b: Rect): Rect {
  const column = Math.max(a.column, b.column);
  const row = Math.max(a.row, b.row);
  const right = Math.min(a.column + a.width, b.column + b.width);
  const bottom = Math.min(a.row + a.height, b.row + b.height);
  return { column, row, width: Math.max(0, right - column), height: Math.max(0, bottom - row) };
}
