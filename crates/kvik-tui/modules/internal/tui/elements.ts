/**
 * The elements of `kvik:tui`: plain objects that describe a screen at each frame. `canvas.render` gives a tree of them
 * to Rust, which lays it out and draws it in one call.
 */

import type {
  BoxElement,
  BoxOptions,
  Element,
  ElementSizing,
  ImageBitmap,
  ImageElement,
  LiveImage,
  PaintElement,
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

export function paint(draw: PaintElement["draw"], options: ElementSizing = {}): PaintElement {
  return { kind: "paint", draw, ...options };
}

export function image(bitmap: ImageBitmap | LiveImage, options: ElementSizing = {}): ImageElement {
  return { kind: "image", image: bitmap, ...options };
}
