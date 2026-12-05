/**
 * The styles of a terminal: the style groups and the palettes of the default theme. A color can name the palette, which
 * follows the color depth and the background of the terminal.
 */
import type { TermColor, TermStyle } from "kvik:internal/tui/native";
import type { CanvasStyle, PaletteColor, Style } from "kvik:tui";

const COLORS = ["fg", "bg", "underlineColor"] as const;
/** The field of the cell style for each color field: the native style names the underline color `ul`. */
const CELL_FIELD = { fg: "fg", bg: "bg", underlineColor: "ul" } as const;
const FLAGS = ["bold", "dim", "italic", "reverse", "underline"] as const;
const NO_STYLE: TermStyle = Object.freeze({});

export type Palette = Readonly<Record<PaletteColor, TermColor>>;

/** The theme of the terminal for each background: the palettes and the style groups. */
export type DefaultTheme = {
  readonly [K in "dark" | "light"]: {
    readonly palette: Palette;
    readonly palette256: Palette;
    readonly groups: Readonly<Record<string, Style>>;
  };
};

/** The palette and the groups for the color depth and the background now. */
interface Look {
  readonly truecolor: boolean;
  readonly palette: Palette;
  readonly groups: Readonly<Record<string, Style>>;
}

export class Styles {
  readonly #truecolor: () => boolean;
  readonly #background: () => "dark" | "light";
  readonly #theme: DefaultTheme;
  readonly #changed: () => void;
  readonly #cache = new Map<string, TermStyle>();
  /** The cell of each group name and of no style, and of each style list or style object by identity. */
  readonly #cells = new Map<string | undefined, TermStyle>();
  #objectCells = new WeakMap<object, TermStyle>();
  /** The look of the cached styles. */
  #look: Look | undefined;

  /**
   * `truecolor` and `background` give the state of the terminal, which picks the palette. The styles read them at the
   * first use and at each `refresh`. `changed` asks for a frame after a refresh.
   */
  constructor(truecolor: () => boolean, background: () => "dark" | "light", theme: DefaultTheme, changed: () => void) {
    this.#truecolor = truecolor;
    this.#background = background;
    this.#theme = theme;
    this.#changed = changed;
  }

  /** Read the color depth and the background of the terminal again, after one of them changed. */
  refresh(): void {
    this.#look = undefined;
    this.#cache.clear();
    this.#cells.clear();
    this.#objectCells = new WeakMap();
    this.#changed();
  }

  /** The look for the color depth and the background of the last read. */
  #lookNow(): Look {
    if (this.#look !== undefined) return this.#look;
    const theme = this.#theme[this.#background()];
    const truecolor = this.#truecolor();
    this.#look = { truecolor, palette: truecolor ? theme.palette : theme.palette256, groups: theme.groups };
    return this.#look;
  }

  /** The cell style of the group `group`, or of the style object `group`. An unknown group has no field. */
  resolve(group: string | Style): TermStyle {
    const look = this.#lookNow();
    if (typeof group !== "string") return this.#cell(group, look, new Set());
    let style = this.#cache.get(group);
    if (style === undefined) {
      style = this.#named(group, look, new Set());
      this.#cache.set(group, style);
    }
    return style;
  }

  /**
   * The cell style of a draw: each item of `style` in order, and a later item wins per field. Each missing `fg` or `bg`
   * then takes its palette color, unless that color is `reset`.
   */
  cell(style: CanvasStyle | undefined): TermStyle {
    const known = typeof style === "object" ? this.#objectCells.get(style) : this.#cells.get(style);
    if (known !== undefined) return known;
    const look = this.#lookNow();
    let merged: TermStyle = NO_STYLE;
    if (Array.isArray(style)) merged = Object.freeze(Object.assign({}, ...style.map((item) => this.resolve(item))));
    else if (style !== undefined) merged = this.resolve(style as string | Style);
    const fg = merged.fg === undefined ? look.palette.fg : "reset";
    const bg = merged.bg === undefined ? look.palette.bg : "reset";
    const shown = (color: TermColor): TermColor => (look.truecolor ? color : indexed(color));
    const cell =
      fg === "reset" && bg === "reset"
        ? merged
        : Object.freeze({
            ...merged,
            ...(fg === "reset" ? {} : { fg: shown(fg) }),
            ...(bg === "reset" ? {} : { bg: shown(bg) }),
          });
    if (typeof style === "object") this.#objectCells.set(style, cell);
    else this.#cells.set(style, cell);
    return cell;
  }

  #named(name: string, look: Look, seen: Set<string>): TermStyle {
    if (seen.has(name)) return {};
    seen.add(name);
    return this.#cell((Object.hasOwn(look.groups, name) ? look.groups[name] : undefined) ?? {}, look, seen);
  }

  /** The cell style of `style`: its inherited group first, then its own fields, with each color from the palette. */
  #cell(style: Style, look: Look, seen: Set<string>): TermStyle {
    const cell: Record<string, unknown> =
      style.inherits === undefined ? {} : { ...this.#named(style.inherits, look, seen) };
    for (const field of COLORS) {
      const color = style[field];
      if (color === undefined) continue;
      const value = isPaletteColor(color, this.#theme.dark.palette) ? look.palette[color] : color;
      cell[CELL_FIELD[field]] = look.truecolor ? value : indexed(value);
    }
    for (const field of FLAGS) {
      const flag = style[field];
      if (flag !== undefined) cell[field] = flag;
    }
    return Object.freeze(cell) as TermStyle;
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

function isPaletteColor(value: unknown, palette: Palette): value is PaletteColor {
  return typeof value === "string" && Object.hasOwn(palette, value);
}
