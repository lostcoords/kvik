/**
 * The elements of `kvik:tui`: plain objects that describe a screen at each frame. `canvas.render` gives a tree of them
 * to Rust, which lays it out and draws it in one call.
 */

import type {
  BoxElement,
  BoxOptions,
  CanvasElement,
  Element,
  ElementSizing,
  StackElement,
  StackOptions,
  TextElement,
  TextOptions,
} from "kvik:tui";

export function text(content: string, options: TextOptions = {}): TextElement {
  return { kind: "text", content, ...options };
}

export function column(children: readonly Element[], options: StackOptions = {}): StackElement {
  return { kind: "column", children, ...options };
}

export function row(children: readonly Element[], options: StackOptions = {}): StackElement {
  return { kind: "row", children, ...options };
}

export function box(child?: Element, options: BoxOptions = {}): BoxElement {
  return child === undefined ? { kind: "box", ...options } : { kind: "box", child, ...options };
}

export function spacer(options: ElementSizing = {}): Element {
  return { kind: "spacer", grow: 1, ...options };
}

export function canvas(draw: CanvasElement["draw"], options: ElementSizing = {}): CanvasElement {
  return { kind: "canvas", draw, ...options };
}
