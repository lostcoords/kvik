/**
 * The cell styles of a terminal: style objects and the style groups of `Markdown`. Without 24-bit color, each
 * `#rrggbb` becomes the nearest of the 256 colors.
 */
import type { TermColor, TermStyle } from "kvik:internal/tui/native";
import type { CanvasStyle, Style } from "kvik:tui";

/** The style groups of `Markdown`. */
const GROUPS: Readonly<Record<string, Style>> = {
  "markdown.strong": { bold: true },
  "markdown.emphasis": { italic: true },
  "markdown.strongEmphasis": { bold: true, italic: true },
  "markdown.code": { dim: true },
  "markdown.heading": { bold: true },
  "markdown.quote": { dim: true },
  "markdown.codeBlock": { dim: true },
  "markdown.rule": { dim: true },
  "markdown.listMark": { dim: true },
  "markdown.tableBorder": { dim: true },
  "markdown.linkText": { underline: true },
  "markdown.link": { dim: true },
};

const FLAGS = ["bold", "dim", "italic", "reverse", "underline"] as const;
const NO_STYLE: TermStyle = Object.freeze({});

export class Styles {
  readonly #truecolor: boolean;
  /** The cell of each group name and of no style, and of each style list or style object by identity. */
  readonly #cells = new Map<string | undefined, TermStyle>();
  readonly #objectCells = new WeakMap<object, TermStyle>();

  constructor(truecolor: boolean) {
    this.#truecolor = truecolor;
  }

  /** The cell style of a draw: each item of `style` in order, and a later item wins per field. */
  cell(style: CanvasStyle | undefined): TermStyle {
    const known = typeof style === "object" ? this.#objectCells.get(style) : this.#cells.get(style);
    if (known !== undefined) return known;
    let cell = NO_STYLE;
    if (Array.isArray(style)) cell = Object.freeze(Object.assign({}, ...style.map((item) => this.#cell(item))));
    else if (style !== undefined) cell = this.#cell(style as string | Style);
    if (typeof style === "object") this.#objectCells.set(style, cell);
    else this.#cells.set(style, cell);
    return cell;
  }

  /** The cell style of the group `style`, or of the style object `style`. An unknown group has no field. */
  #cell(style: string | Style): TermStyle {
    const source = typeof style === "string" ? (Object.hasOwn(GROUPS, style) ? GROUPS[style] : undefined) : style;
    const cell: { -readonly [K in keyof TermStyle]: TermStyle[K] } = {};
    if (source?.fg !== undefined) cell.fg = this.#color(source.fg);
    if (source?.bg !== undefined) cell.bg = this.#color(source.bg);
    if (source?.underlineColor !== undefined) cell.ul = this.#color(source.underlineColor);
    for (const field of FLAGS) {
      if (source?.[field] !== undefined) cell[field] = source[field];
    }
    return Object.freeze(cell);
  }

  #color(color: TermColor): TermColor {
    return this.#truecolor ? color : indexed(color);
  }
}

/** The steps of the color cube of the 256-color palette, which starts at index 16. */
const CUBE = [0, 95, 135, 175, 215, 255];

/** `color` for a terminal without 24-bit color: a `#rrggbb` becomes the nearest index of the cube or the grays. */
function indexed(color: TermColor): TermColor {
  if (typeof color !== "string" || !color.startsWith("#")) return color;
  const parts = [1, 3, 5].map((at) => Number.parseInt(color.slice(at, at + 2), 16));
  const distance = (others: readonly number[]): number =>
    others.reduce((sum, other, at) => sum + (other - (parts[at] as number)) ** 2, 0);
  const steps = parts.map((part) =>
    CUBE.reduce((best, step, at) => (Math.abs(step - part) < Math.abs((CUBE[best] as number) - part) ? at : best), 0),
  );
  const [red, green, blue] = steps as [number, number, number];
  const gray = Math.min(23, Math.max(0, Math.round((parts.reduce((sum, part) => sum + part, 0) / 3 - 8) / 10)));
  const level = 8 + 10 * gray;
  const cube = distance(steps.map((step) => CUBE[step] as number));
  return cube <= distance([level, level, level]) ? 16 + 36 * red + 6 * green + blue : 232 + gray;
}
