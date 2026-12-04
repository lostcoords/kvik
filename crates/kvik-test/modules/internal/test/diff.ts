/**
 * The diff of a failed assertion, as `@std/assert` writes it with `NO_COLOR`: the lines of the actual and the expected
 * text, each one marked as removed, added, or common. The source:
 * https://jsr.io/@std/internal@1.0.14 (`diff.ts`, `diff_str.ts`, `build_message.ts`; MIT license, the Deno authors).
 * Without colors, the word diff of std changes no text, so this module has the line diff only.
 */

/** How a line of the diff differs: in the actual text only, in the expected text only, or in both. */
export type DiffType = "removed" | "added" | "common";

/** One line of a diff. */
export interface DiffResult<T> {
  readonly type: DiffType;
  readonly value: T;
}

/** The point of a diagonal that the search reached, and the place of its route. */
interface FarthestPoint {
  y: number;
  id: number;
}

/** A step of a route: a line of the longer list, a line of both lists, or a line of the shorter list. */
const REMOVED = 1;
const COMMON = 2;
const ADDED = 3;

/**
 * The diff of `actual` and `expected`, with the O(ND) algorithm of Myers, as std computes it.
 *
 * @param actual The lines of the actual value.
 * @param expected The lines of the expected value.
 * @returns The lines of the diff, in order.
 */
export function diff<T>(actual: readonly T[], expected: readonly T[]): DiffResult<T>[] {
  let prefixLength = 0;
  while (
    prefixLength < Math.min(actual.length, expected.length) &&
    actual[prefixLength] !== undefined &&
    actual[prefixLength] === expected[prefixLength]
  ) {
    prefixLength += 1;
  }
  const prefix = actual.slice(0, prefixLength).map((value): DiffResult<T> => ({ type: "common", value }));
  const swapped = expected.length - prefixLength > actual.length - prefixLength;
  const longer = (swapped ? expected : actual).slice(prefixLength);
  const shorter = (swapped ? actual : expected).slice(prefixLength);
  const longerOnly: DiffType = swapped ? "added" : "removed";
  const shorterOnly: DiffType = swapped ? "removed" : "added";
  if (longer.length === 0 && shorter.length === 0) return prefix;
  if (shorter.length === 0) return [...prefix, ...longer.map((value) => ({ type: longerOnly, value }))];

  const offset = shorter.length;
  const delta = longer.length - shorter.length;
  const size = longer.length + shorter.length + 1;
  const points: FarthestPoint[] = Array.from({ length: size }, () => ({ y: -1, id: -1 }));
  const routes = new Uint32Array((longer.length * shorter.length + size + 1) * 2);
  const typesOffset = routes.length / 2;
  let pointer = 0;

  /**
   * The next point on the diagonal `k`, from the point on its left (`slide`) or on its right (`down`), followed down
   * its common lines.
   */
  const snake = (k: number, slide: FarthestPoint | undefined, down: FarthestPoint | undefined): FarthestPoint => {
    let point: FarthestPoint;
    if (slide?.y === -1 && down?.y === -1) {
      point = { y: 0, id: 0 };
    } else {
      const adding = down?.y === -1 || k === longer.length || (slide?.y ?? 0) > (down?.y ?? 0) + 1;
      const from = adding ? slide : down;
      if (from === undefined) throw new Error("Unexpected missing FarthestPoint");
      pointer += 1;
      routes[pointer] = from.id;
      routes[pointer + typesOffset] = adding ? ADDED : REMOVED;
      point = { y: adding ? from.y : from.y + 1, id: pointer };
    }
    while (point.y + k < longer.length && point.y < shorter.length && longer[point.y + k] === shorter[point.y]) {
      pointer += 1;
      routes[pointer] = point.id;
      routes[pointer + typesOffset] = COMMON;
      point.id = pointer;
      point.y += 1;
    }
    return point;
  };

  let current = points[delta + offset] as FarthestPoint;
  let extent = -1;
  while (current.y < shorter.length) {
    extent += 1;
    for (let k = -extent; k < delta; k += 1) {
      points[k + offset] = snake(k, points[k + offset - 1], points[k + offset + 1]);
    }
    for (let k = delta + extent; k > delta; k -= 1) {
      points[k + offset] = snake(k, points[k + offset - 1], points[k + offset + 1]);
    }
    points[delta + offset] = snake(delta, points[delta + offset - 1], points[delta + offset + 1]);
    current = points[delta + offset] as FarthestPoint;
  }

  const lines: DiffResult<T>[] = [];
  let longerIndex = longer.length - 1;
  let shorterIndex = shorter.length - 1;
  let route = routes[current.id] ?? 0;
  let type = routes[current.id + typesOffset] ?? 0;
  while (route !== 0 || type !== 0) {
    const previous = route;
    if (type === REMOVED) {
      lines.push({ type: shorterOnly, value: shorter[shorterIndex] as T });
      shorterIndex -= 1;
    } else if (type === ADDED) {
      lines.push({ type: longerOnly, value: longer[longerIndex] as T });
      longerIndex -= 1;
    } else {
      lines.push({ type: "common", value: longer[longerIndex] as T });
      longerIndex -= 1;
      shorterIndex -= 1;
    }
    route = routes[previous] ?? 0;
    type = routes[previous + typesOffset] ?? 0;
  }
  return [...prefix, ...lines.reverse()];
}

/**
 * `text` with its control characters as escapes, and a line break after each escaped line break, as std shows a
 * string in a diff.
 *
 * @param text The text.
 * @returns The escaped text.
 */
function escapeForDiff(text: string): string {
  return text
    .replaceAll("\\", "\\\\")
    .replaceAll("\b", "\\b")
    .replaceAll("\f", "\\f")
    .replaceAll("\t", "\\t")
    .replaceAll("\v", "\\v")
    .replaceAll(/\r\n|\r|\n/g, (lineBreak) =>
      lineBreak === "\r" ? "\\r" : lineBreak === "\n" ? "\\n\n" : "\\r\\n\r\n",
    );
}

/**
 * The lines of `text`, each one with its line break.
 *
 * @param text The text.
 * @returns The lines.
 */
function linesOf(text: string): string[] {
  const lines: string[] = [];
  for (const [index, part] of text
    .split(/(\n|\r\n)/)
    .filter((piece) => piece !== "")
    .entries()) {
    if (index % 2 === 1) lines[lines.length - 1] += part;
    else lines.push(part);
  }
  return lines;
}

/**
 * The diff of two strings by lines, as std computes it for `assertEquals` of two strings.
 *
 * @param actual The actual string.
 * @param expected The expected string.
 * @returns The lines of the diff.
 */
export function diffStr(actual: string, expected: string): DiffResult<string>[] {
  return diff(linesOf(`${escapeForDiff(actual)}\n`), linesOf(`${escapeForDiff(expected)}\n`));
}

/**
 * The lines of the message of a diff, as std writes them without colors.
 *
 * @param results The lines of the diff.
 * @param stringDiff Whether the diff is of two strings, whose lines keep their line breaks.
 * @returns The lines of the message.
 */
export function buildMessage(results: readonly DiffResult<string>[], stringDiff: boolean): string[] {
  const signs: Readonly<Record<DiffType, string>> = { added: "+   ", removed: "-   ", common: "    " };
  const lines = results.map((result) => `${signs[result.type]}${result.value}`);
  return ["", "", "    [Diff] Actual / Expected", "", "", ...(stringDiff ? [lines.join("")] : lines), ""];
}
