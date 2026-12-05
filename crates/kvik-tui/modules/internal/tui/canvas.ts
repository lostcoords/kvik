/** The canvas of `onDraw` and of a `paint` element: local cells over a screen origin, clipped to a clip rect. */

import { ImageBitmap } from "kvik:internal/tui/image";
import { termDrawTree, termFill, termImage, termText } from "kvik:internal/tui/native";
import type { Styles } from "kvik:internal/tui/styles";
import type { Canvas, CanvasStyle, Element, Rect } from "kvik:tui";

/** The canvas of the screen rect `rect`, clipped to `clip`, both in absolute cells. */
export function createCanvas(styles: Styles, rect: Rect, clip: Rect): Canvas {
  return {
    width: rect.width,
    height: rect.height,
    text(column: number, row: number, text: string, style?: CanvasStyle): number {
      const line = rect.row + row;
      const right = line >= clip.row && line < clip.row + clip.height ? clip.column + clip.width : clip.column;
      const cell = styles.cell(style);
      return termText(rect.column + column, line, text.toWellFormed(), cell, clip.column, right) - rect.column;
    },
    fill(column: number, row: number, width: number, height: number, style?: CanvasStyle): void {
      const shown = intersect(clip, { column: rect.column + column, row: rect.row + row, width, height });
      if (shown.width > 0 && shown.height > 0) {
        termFill(shown.column, shown.row, shown.width, shown.height, styles.cell(style));
      }
    },
    drawImage(image, column: number, row: number, width: number, height: number): void {
      const id = image instanceof ImageBitmap ? image.id : undefined;
      if (id === undefined) return;
      const bounds = [clip.column, clip.row, clip.column + clip.width, clip.row + clip.height] as const;
      termImage(rect.column + column, rect.row + row, id, width, height, bounds);
    },
    region(column: number, row: number, width: number, height: number): Canvas {
      const part = {
        column: rect.column + column,
        row: rect.row + row,
        width: Math.max(0, width),
        height: Math.max(0, height),
      };
      return createCanvas(styles, part, intersect(clip, part));
    },
    render(tree: Element): void {
      const shown = intersect(clip, rect);
      const canvases = termDrawTree(tree, shown.column, shown.row, shown.width, shown.height, (style, over) =>
        styles.cell(layered(style, over)),
      );
      for (const entry of canvases) {
        const part = { column: entry.column, row: entry.row, width: entry.width, height: entry.height };
        entry.draw(createCanvas(styles, part, part));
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
