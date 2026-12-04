/**
 * `Block` and `Paragraph` of `kvik:tui`, as in ratatui: a block draws a border and a title around an area and gives the
 * area inside; a paragraph draws text that wraps at the width of its area.
 */

import { measure, truncate, wrap } from "kvik:internal/tui/text";
import type { BlockOptions, BorderType, Canvas, CanvasStyle, ParagraphOptions, Rect } from "kvik:tui";

/** The characters of each border type: the corners top left, top right, bottom left, bottom right, then the lines. */
const BORDERS: Readonly<Record<BorderType, readonly [string, string, string, string, string, string]>> = {
  plain: ["┌", "┐", "└", "┘", "─", "│"],
  rounded: ["╭", "╮", "╰", "╯", "─", "│"],
  double: ["╔", "╗", "╚", "╝", "═", "║"],
  thick: ["┏", "┓", "┗", "┛", "━", "┃"],
};

export class Block {
  readonly title: string | undefined;
  readonly borders: boolean;
  readonly border: BorderType;
  readonly padding: number;
  readonly style: CanvasStyle | undefined;
  readonly borderStyle: CanvasStyle | undefined;
  readonly titleStyle: CanvasStyle | undefined;

  constructor(options: BlockOptions = {}) {
    this.title = options.title;
    this.borders = options.borders ?? true;
    this.border = options.border ?? "plain";
    this.padding = Math.max(0, Math.floor(options.padding ?? 0));
    this.style = options.style;
    this.borderStyle = options.borderStyle;
    this.titleStyle = options.titleStyle;
  }

  /**
   * The area inside the border, the title, and the padding of a block drawn in `area`.
   *
   * @param area The area of the block.
   * @returns The inner area. It has no cells when the block takes each cell.
   */
  inner(area: Rect): Rect {
    const edge = this.borders ? 1 : 0;
    const top = this.borders || this.title === undefined ? edge : 1;
    const column = area.column + edge + this.padding;
    const row = area.row + top + this.padding;
    return {
      column,
      row,
      width: Math.max(0, area.width - 2 * (edge + this.padding)),
      height: Math.max(0, area.height - top - edge - 2 * this.padding),
    };
  }

  /**
   * Draw the block in `area` of `canvas`: its fill, its border, and its title on the top row.
   *
   * @param canvas The canvas.
   * @param area The area of the block.
   */
  draw(canvas: Canvas, area: Rect): void {
    const region = canvas.region(area.column, area.row, area.width, area.height);
    const { width, height } = area;
    if (width <= 0 || height <= 0) return;
    if (this.style !== undefined) region.fill(0, 0, width, height, this.style);
    if (this.borders && width >= 2 && height >= 2) {
      const [topLeft, topRight, bottomLeft, bottomRight, line, side] = BORDERS[this.border];
      const across = line.repeat(width - 2);
      region.text(0, 0, `${topLeft}${across}${topRight}`, this.borderStyle);
      region.text(0, height - 1, `${bottomLeft}${across}${bottomRight}`, this.borderStyle);
      for (let row = 1; row < height - 1; row += 1) {
        region.text(0, row, side, this.borderStyle);
        region.text(width - 1, row, side, this.borderStyle);
      }
    }
    if (this.title !== undefined) {
      const edge = this.borders ? 1 : 0;
      region.text(edge, 0, truncate(this.title, width - 2 * edge), this.titleStyle);
    }
  }
}

export class Paragraph {
  readonly text: string;
  readonly wrap: boolean;
  readonly align: "left" | "center" | "right";
  readonly scroll: number;
  readonly style: CanvasStyle | undefined;

  constructor(text: string, options: ParagraphOptions = {}) {
    this.text = text;
    this.wrap = options.wrap ?? true;
    this.align = options.align ?? "left";
    this.scroll = Math.max(0, Math.floor(options.scroll ?? 0));
    this.style = options.style;
  }

  /**
   * The rows of the text at `width` cells: wrapped, or one for each line.
   *
   * @param width The width of the area.
   * @returns The text of each row.
   */
  lines(width: number): string[] {
    if (!this.wrap) return this.text.split("\n");
    const packed = wrap(this.text, width);
    const rows: string[] = [];
    for (let at = 0; at < packed.length; at += 3) rows.push(this.text.slice(packed[at], packed[at + 1]));
    return rows;
  }

  /**
   * Draw the rows of the text in `area` of `canvas`, from the row `scroll`. A row past the width of the area is cut.
   *
   * @param canvas The canvas.
   * @param area The area of the paragraph.
   */
  draw(canvas: Canvas, area: Rect): void {
    if (area.width <= 0 || area.height <= 0) return;
    const region = canvas.region(area.column, area.row, area.width, area.height);
    const rows = this.lines(area.width);
    for (let row = 0; row < area.height; row += 1) {
      const text = rows[row + this.scroll];
      if (text === undefined) return;
      let column = 0;
      if (this.align !== "left") {
        const room = Math.max(0, area.width - measure(text));
        column = this.align === "center" ? Math.floor(room / 2) : room;
      }
      region.text(column, row, text, this.style);
    }
  }
}
