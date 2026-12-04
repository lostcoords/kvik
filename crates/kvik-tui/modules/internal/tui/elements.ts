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
  SpacerElement,
  StackElement,
  StackOptions,
  Style,
  TerminalKeyEvent,
  TextareaElement,
  TextareaOptions,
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

export function box(child: Element, options: BoxOptions = {}): BoxElement {
  return { kind: "box", child, ...options };
}

export function spacer(options: ElementSizing = {}): SpacerElement {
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
  selectedIndex: number;
  scroll = 0;
  height = 0;
  length = 0;

  constructor(selectedIndex = -1) {
    this.selectedIndex = selectedIndex;
  }

  select(index: number): void {
    this.selectedIndex = index;
  }

  selectNext(): void {
    this.selectedIndex = this.#clamp(this.selectedIndex + 1);
  }

  selectPrevious(): void {
    this.selectedIndex = this.#clamp(this.selectedIndex - 1);
  }

  selectFirst(): void {
    this.selectedIndex = this.#clamp(0);
  }

  selectLast(): void {
    this.selectedIndex = this.length - 1;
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
        this.selectedIndex = this.#clamp(Math.max(0, this.selectedIndex) + page);
        return true;
      case "PageUp":
        this.selectedIndex = this.#clamp(this.selectedIndex - page);
        return true;
      default:
        return false;
    }
  }

  /**
   * The item of `index`, cut to the items of the last render: -1 for an empty list.
   *
   * @param index The index to cut.
   * @returns The cut index.
   */
  #clamp(index: number): number {
    return Math.min(Math.max(0, index), this.length - 1);
  }
}

/** The style of the selection of an input without a `selectionStyle`. */
const MARKED: Style = Object.freeze({ reverse: true });
/** The style of a placeholder without a `placeholderStyle`. */
const FAINT: Style = Object.freeze({ dim: true });

export function input(state: InputState, options: InputOptions = {}): InputElement {
  return { kind: "input", state, selectionStyle: MARKED, placeholderStyle: FAINT, ...options };
}

export function textarea(state: TextareaState, options: TextareaOptions = {}): TextareaElement {
  return { kind: "textarea", state, selectionStyle: MARKED, placeholderStyle: FAINT, ...options };
}

export function layers(children: readonly Element[], options: LayersOptions = {}): LayersElement {
  return { kind: "layers", children, ...options };
}
