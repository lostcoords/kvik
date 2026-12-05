/** The text helpers of `kvik:tui`, with the native width rules. Offsets are UTF-16 units. Widths are terminal cells. */
import { termFit, termGraphemes, termMeasure, termWrap } from "kvik:internal/tui/native";

export function measure(text: string): number {
  return termMeasure(text.toWellFormed());
}

export function graphemes(text: string): Int32Array {
  return termGraphemes(text.toWellFormed());
}

export function fit(text: string, cells: number): number {
  return termFit(text.toWellFormed(), cells);
}

export function truncate(text: string, width: number): string {
  if (width <= 0) return "";
  if (measure(text) <= width) return text;
  return `${text.slice(0, fit(text, width - 1))}…`;
}

export function wrap(text: string, width: number, head = 0): Int32Array {
  return termWrap(text.toWellFormed(), width, head);
}
