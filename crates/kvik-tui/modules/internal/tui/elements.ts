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
  InputElement,
  InputOptions,
  InputState,
  LayersElement,
  LayersOptions,
  ListElement,
  ListItem,
  ListOptions,
  LiveImage,
  PaintElement,
  StackElement,
  StackOptions,
  Style,
  TerminalKeyEvent,
  TextareaElement,
  TextareaState,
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

/** The style of the selected row of a list without a `selectedStyle`. */
const SELECTED: Style = Object.freeze({ reverse: true });

export function list(items: readonly (string | ListItem)[], options: ListOptions): ListElement {
  return { kind: "list", items, selectedStyle: SELECTED, ...options };
}

export class ListState {
  selected: number | undefined;
  offset = 0;
  height = 0;

  constructor(selected?: number) {
    this.selected = selected;
  }

  select(index: number | undefined): void {
    this.selected = index;
  }

  selectNext(): void {
    this.selected = this.selected === undefined ? 0 : this.selected + 1;
  }

  selectPrevious(): void {
    this.selected = this.selected === undefined ? 0 : Math.max(0, this.selected - 1);
  }

  selectFirst(): void {
    this.selected = 0;
  }

  selectLast(): void {
    this.selected = Number.MAX_SAFE_INTEGER;
  }

  handleKey(event: TerminalKeyEvent): boolean {
    const page = Math.max(1, this.height - 1);
    switch (event.key) {
      case "ArrowDown":
        this.selectNext();
        return true;
      case "ArrowUp":
        this.selectPrevious();
        return true;
      case "Home":
        this.selectFirst();
        return true;
      case "End":
        this.selectLast();
        return true;
      case "PageDown":
        this.selected = (this.selected ?? 0) + page;
        return true;
      case "PageUp":
        this.selected = Math.max(0, (this.selected ?? 0) - page);
        return true;
      default:
        return false;
    }
  }
}

/** The style of the selection of an input without a `selectionStyle`. */
const MARKED: Style = Object.freeze({ reverse: true });
/** The style of a placeholder without a `placeholderStyle`. */
const FAINT: Style = Object.freeze({ dim: true });

export function input(state: InputState, options: InputOptions = {}): InputElement {
  return { kind: "input", state, selectionStyle: MARKED, placeholderStyle: FAINT, ...options };
}

export function textarea(state: TextareaState, options: InputOptions = {}): TextareaElement {
  return { kind: "textarea", state, selectionStyle: MARKED, placeholderStyle: FAINT, ...options };
}

export function layers(children: readonly Element[], options: LayersOptions = {}): LayersElement {
  return { kind: "layers", children, ...options };
}
