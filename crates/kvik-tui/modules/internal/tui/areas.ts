/**
 * `Layout` of `kvik:tui`: it splits a rect into rects along one axis by constraints, as `Layout` of ratatui. A fixed
 * constraint takes its cells first; the cells that are left go to `fill`, `min`, and `max` by weight. When the fixed
 * constraints need more cells than the area has, the last rects shrink first.
 */

import type { Areas, Constraint, LayoutOptions, Rect } from "kvik:tui";

/** A constraint that takes a share of the cells that are left, and its upper bound. */
interface Grower {
  readonly index: number;
  readonly weight: number;
  readonly cap: number;
}

/**
 * The size of each constraint along an axis of `total` cells.
 *
 * @param total The cells of the axis, after the margin and the spacing.
 * @param constraints The constraints, in order.
 * @returns One size for each constraint. The sum is at most `total`.
 */
export function sizes(total: number, constraints: readonly Constraint[]): number[] {
  const result = constraints.map((constraint) => {
    if ("length" in constraint) return whole(constraint.length);
    if ("percentage" in constraint) return Math.floor((total * whole(constraint.percentage)) / 100);
    if ("ratio" in constraint) {
      const [part, of] = constraint.ratio;
      return of > 0 ? Math.floor((total * whole(part)) / of) : 0;
    }
    if ("min" in constraint) return whole(constraint.min);
    return 0;
  });

  let over = result.reduce((sum, size) => sum + size, 0) - total;
  for (let index = result.length - 1; over > 0 && index >= 0; index -= 1) {
    const cut = Math.min(over, result[index] as number);
    result[index] = (result[index] as number) - cut;
    over -= cut;
  }
  if (over >= 0) return result;

  let left = -over;
  let growers: Grower[] = [];
  constraints.forEach((constraint, index) => {
    if ("fill" in constraint) growers.push({ index, weight: whole(constraint.fill), cap: Number.POSITIVE_INFINITY });
    else if ("min" in constraint) growers.push({ index, weight: 1, cap: Number.POSITIVE_INFINITY });
    else if ("max" in constraint) growers.push({ index, weight: 1, cap: whole(constraint.max) });
  });
  while (left > 0) {
    growers = growers.filter((grower) => grower.weight > 0 && (result[grower.index] as number) < grower.cap);
    const weights = growers.reduce((sum, grower) => sum + grower.weight, 0);
    if (weights === 0) break;
    const shares = growers.map((grower) => Math.floor((left * grower.weight) / weights));
    let rest = left - shares.reduce((sum, share) => sum + share, 0);
    let given = 0;
    growers.forEach((grower, at) => {
      const extra = rest > 0 ? 1 : 0;
      rest -= extra;
      const room = grower.cap - (result[grower.index] as number);
      const add = Math.min(room, (shares[at] as number) + extra);
      result[grower.index] = (result[grower.index] as number) + add;
      given += add;
    });
    left -= given;
    if (given === 0) break;
  }
  return result;
}

/** A count of cells: a finite number from 0, cut to an integer. */
function whole(value: number): number {
  return Number.isFinite(value) && value > 0 ? Math.floor(value) : 0;
}

export class Layout<C extends readonly Constraint[] = readonly Constraint[]> {
  readonly direction: "vertical" | "horizontal";
  readonly constraints: C;
  readonly spacing: number;
  readonly margin: number;

  /**
   * A layout of rects from top to bottom.
   *
   * @param constraints One constraint for each rect.
   * @param options The spacing between two rects and the margin around them.
   * @returns The layout.
   */
  static vertical<const C extends readonly Constraint[]>(constraints: C, options?: LayoutOptions): Layout<C> {
    return new Layout("vertical", constraints, options);
  }

  /**
   * A layout of rects from left to right.
   *
   * @param constraints One constraint for each rect.
   * @param options The spacing between two rects and the margin around them.
   * @returns The layout.
   */
  static horizontal<const C extends readonly Constraint[]>(constraints: C, options?: LayoutOptions): Layout<C> {
    return new Layout("horizontal", constraints, options);
  }

  private constructor(direction: "vertical" | "horizontal", constraints: C, options: LayoutOptions = {}) {
    this.direction = direction;
    this.constraints = constraints;
    this.spacing = whole(options.spacing ?? 0);
    this.margin = whole(options.margin ?? 0);
  }

  /**
   * Split `area` into one rect for each constraint.
   *
   * @param area The rect to split.
   * @returns The rects, in the order of the constraints.
   */
  split(area: Rect): Areas<C> {
    const inner = {
      column: area.column + this.margin,
      row: area.row + this.margin,
      width: Math.max(0, area.width - 2 * this.margin),
      height: Math.max(0, area.height - 2 * this.margin),
    };
    const vertical = this.direction === "vertical";
    const length = vertical ? inner.height : inner.width;
    const gaps = this.spacing * Math.max(0, this.constraints.length - 1);
    const parts = sizes(Math.max(0, length - gaps), this.constraints);
    let at = vertical ? inner.row : inner.column;
    const rects = parts.map((size) => {
      const rect = vertical
        ? { column: inner.column, row: at, width: inner.width, height: size }
        : { column: at, row: inner.row, width: size, height: inner.height };
      at += size + this.spacing;
      return rect;
    });
    return rects as Areas<C>;
  }
}
