/**
 * A spike of an element tree, to measure it against the canvas helpers: each frame builds a tree of plain objects, and
 * `drawTree` gives it to Rust, which lays it out and draws it in one call. Only the benchmark imports it.
 */

import { termDrawTree } from "kvik:internal/tui/native";
import type { BorderType, Style } from "kvik:tui";

export interface Sizing {
  readonly width?: number;
  readonly height?: number;
  readonly grow?: number;
}

export interface TextElement extends Sizing {
  readonly kind: "text";
  readonly content: string;
  readonly wrap?: boolean;
  readonly scroll?: number;
  readonly align?: "left" | "center" | "right";
  readonly style?: Style;
}

export interface StackElement extends Sizing {
  readonly kind: "column" | "row";
  readonly children: readonly Element[];
  readonly gap?: number;
  readonly padding?: number;
}

export interface BoxElement extends Sizing {
  readonly kind: "box";
  readonly child?: Element;
  readonly title?: string;
  readonly borderStyle?: BorderType | "single" | "heavy";
  readonly padding?: number;
  readonly style?: Style;
  readonly titleStyle?: Style;
}

export type Element = TextElement | StackElement | BoxElement;

export function text(content: string, options: Omit<TextElement, "kind" | "content"> = {}): TextElement {
  return { kind: "text", content, ...options };
}

export function column(
  children: readonly Element[],
  options: Omit<StackElement, "kind" | "children"> = {},
): StackElement {
  return { kind: "column", children, ...options };
}

export function row(children: readonly Element[], options: Omit<StackElement, "kind" | "children"> = {}): StackElement {
  return { kind: "row", children, ...options };
}

export function box(child: Element | undefined, options: Omit<BoxElement, "kind" | "child"> = {}): BoxElement {
  return child === undefined ? { kind: "box", ...options } : { kind: "box", child, ...options };
}

/**
 * Lay out `tree` on the whole screen, and draw it. Call it in `onDraw`.
 *
 * @param tree The element tree of this frame.
 */
export function drawTree(tree: Element): void {
  termDrawTree(tree);
}
