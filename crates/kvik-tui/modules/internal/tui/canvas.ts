/** The canvas of `onDraw` and of a `paint` element: local cells over a screen origin, clipped to a clip rect. */

import { ImageBitmap } from "kvik:internal/tui/image";
import { type TermStyle, termDrawTree } from "kvik:internal/tui/native";
import type { Canvas, CanvasStyle, Element, Rect } from "kvik:tui";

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

/** The canvas of the screen rect `rect`, clipped to `clip`, both in absolute cells. */
export function createCanvas(screen: Screen, rect: Rect, clip: Rect): Canvas {
  return {
    width: rect.width,
    height: rect.height,
    text(column: number, row: number, text: string, style?: CanvasStyle): number {
      const line = rect.row + row;
      const right = line >= clip.row && line < clip.row + clip.height ? clip.column + clip.width : clip.column;
      const cell = screen.resolve(style);
      return screen.text(rect.column + column, line, text, cell, clip.column, right) - rect.column;
    },
    fill(column: number, row: number, width: number, height: number, style?: CanvasStyle): void {
      const shown = intersect(clip, { column: rect.column + column, row: rect.row + row, width, height });
      if (shown.width > 0 && shown.height > 0) {
        screen.fill(shown.column, shown.row, shown.width, shown.height, screen.resolve(style));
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
      return createCanvas(screen, part, intersect(clip, part));
    },
    render(tree: Element): void {
      const shown = intersect(clip, rect);
      const canvases = termDrawTree(tree, shown.column, shown.row, shown.width, shown.height, (style, over) =>
        screen.resolve(layered(style, over)),
      );
      for (const entry of canvases) {
        const part = { column: entry.column, row: entry.row, width: entry.width, height: entry.height };
        entry.draw(createCanvas(screen, part, part));
      }
    },
  };
}

/** `over` on top of `under`: a later style wins per field. */
function layered(under: CanvasStyle | undefined, over: CanvasStyle | undefined): CanvasStyle | undefined {
  if (under === undefined || over === undefined) return over ?? under;
  return [under, over].flat() as CanvasStyle;
}

/** The part of `a` inside `b`; an empty part has a width or a height of 0. */
function intersect(a: Rect, b: Rect): Rect {
  const column = Math.max(a.column, b.column);
  const row = Math.max(a.row, b.row);
  const right = Math.min(a.column + a.width, b.column + b.width);
  const bottom = Math.min(a.row + a.height, b.row + b.height);
  return { column, row, width: Math.max(0, right - column), height: Math.max(0, bottom - row) };
}
