/** The canvas of `onDraw` and of a `paint` element: local cells over a screen origin, clipped to a clip rect. */

import { ImageBitmap } from "kvik:internal/tui/image";
import { termDrawTree, termFill, termImage, termText } from "kvik:internal/tui/native";
import { drawInput, drawList } from "kvik:internal/tui/widgets";
import type {
  Canvas,
  CanvasStyle,
  Element,
  InputElement,
  ListElement,
  PaintElement,
  Rect,
  TextareaElement,
} from "kvik:tui";

/** The canvas of the screen rect `rect`, clipped to `clip`, both in absolute cells. */
export function createCanvas(rect: Rect, clip: Rect): Canvas {
  return {
    width: rect.width,
    height: rect.height,
    text(column: number, row: number, text: string, style?: CanvasStyle): number {
      const line = rect.row + row;
      const right = line >= clip.row && line < clip.row + clip.height ? clip.column + clip.width : clip.column;
      return termText(rect.column + column, line, text.toWellFormed(), style, clip.column, right) - rect.column;
    },
    fill(column: number, row: number, width: number, height: number, style?: CanvasStyle): void {
      const shown = intersect(clip, { column: rect.column + column, row: rect.row + row, width, height });
      if (shown.width > 0 && shown.height > 0) {
        termFill(shown.column, shown.row, shown.width, shown.height, style);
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
      return createCanvas(part, intersect(clip, part));
    },
    render(tree: Element): void {
      const shown = intersect(clip, rect);
      termDrawTree(tree, shown.column, shown.row, shown.width, shown.height, paintElement);
    },
  };
}

/** Draw `element`, an element that draws itself, in its rect of the screen. */
function paintElement(
  element: PaintElement | ListElement | InputElement | TextareaElement,
  column: number,
  row: number,
  width: number,
  height: number,
): void {
  const rect = { column, row, width, height };
  const canvas = createCanvas(rect, rect);
  if (element.kind === "paint") element.draw(canvas);
  else if (element.kind === "list") drawList(element, canvas);
  else drawInput(element, canvas, rect);
}

/** The part of `a` inside `b`; an empty part has a width or a height of 0. */
function intersect(a: Rect, b: Rect): Rect {
  const column = Math.max(a.column, b.column);
  const row = Math.max(a.row, b.row);
  const right = Math.min(a.column + a.width, b.column + b.width);
  const bottom = Math.min(a.row + a.height, b.row + b.height);
  return { column, row, width: Math.max(0, right - column), height: Math.max(0, bottom - row) };
}
