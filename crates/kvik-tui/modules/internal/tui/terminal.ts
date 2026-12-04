/**
 * The `Terminal` of `kvik:tui`: the terminal of a program that draws itself. It opens the terminal, gives each event to
 * its callback with the key names of the web, and calls `onDraw` with a canvas of the whole screen at each frame.
 */

import { type TermEvent, term } from "kvik:internal/term";
import { createCanvas, type Screen } from "kvik:internal/tui/canvas";
import { DEFAULT_THEME } from "kvik:internal/tui/default-theme";
import { termImage, termImages, termOpen } from "kvik:internal/tui/native";
import { Styles } from "kvik:internal/tui/styles";
import type { Cursor, KeyEvent, Size, TerminalKeyEvent, TerminalOptions } from "kvik:tui";

/** The web names of the keys that are not characters. */
const KEY_NAMES: Readonly<Record<string, string>> = {
  enter: "Enter",
  tab: "Tab",
  backspace: "Backspace",
  esc: "Escape",
  insert: "Insert",
  delete: "Delete",
  left: "ArrowLeft",
  right: "ArrowRight",
  up: "ArrowUp",
  down: "ArrowDown",
  pageup: "PageUp",
  pagedown: "PageDown",
  home: "Home",
  end: "End",
  menu: "ContextMenu",
};

/**
 * The key event of the web shape for `event`: `key` is the web name of the key, or the character that it types, else
 * its character.
 *
 * @param event The key event of the frame loop.
 * @returns The key event of `Terminal`.
 */
export function webKey(event: KeyEvent): TerminalKeyEvent {
  let key: string;
  if (event.code === "character") key = event.text !== "" ? event.text : event.character;
  else if (/^f\d+$/.test(event.code)) key = event.code.toUpperCase();
  else key = KEY_NAMES[event.code] ?? "Unidentified";
  return {
    type: "key",
    key,
    text: event.text,
    ctrlKey: event.modifiers.ctrl,
    altKey: event.modifiers.alt,
    shiftKey: event.modifiers.shift,
    metaKey: event.modifiers.meta,
    superKey: event.modifiers.super,
    hyperKey: event.modifiers.hyper,
  };
}

/** Only `Terminal.open` makes a `Terminal`. */
const OPENING = Symbol("opening");

export class Terminal implements Disposable {
  readonly #options: TerminalOptions;
  readonly #styles: Styles;
  #title: string | undefined;
  #closed = false;
  /** The cursor of the next frames. */
  cursor: Cursor | undefined;

  /**
   * Open the terminal of the process, and give each event to the callbacks of `options`.
   *
   * @param options The callbacks.
   * @returns The open terminal.
   */
  static async open(options: TerminalOptions = {}): Promise<Terminal> {
    await termOpen();
    const terminal = new Terminal(OPENING, options);
    term.run({
      event: (event: TermEvent) => terminal.#event(event),
      draw: () => terminal.#draw(),
    });
    return terminal;
  }

  private constructor(key: typeof OPENING, options: TerminalOptions) {
    if (key !== OPENING) throw new TypeError("Illegal constructor: use Terminal.open");
    this.#options = options;
    this.#styles = new Styles(
      () => term.truecolor,
      () => term.background,
      DEFAULT_THEME,
      () => term.requestFrame(),
    );
  }

  get size(): Size {
    return { width: term.width, height: term.height };
  }

  get background(): "dark" | "light" {
    return term.background;
  }

  get truecolor(): boolean {
    return term.truecolor;
  }

  get images(): boolean {
    return termImages();
  }

  get title(): string | undefined {
    return this.#title;
  }

  set title(title: string | undefined) {
    this.#title = title;
    term.title(title);
  }

  requestFrame(delay?: number): void {
    term.requestFrame(delay);
  }

  copy(text: string): void {
    term.copy(text);
  }

  suspend(): void {
    term.suspend();
  }

  close(text?: string): void {
    if (this.#closed) return;
    this.#closed = true;
    term.quit(text);
  }

  [Symbol.dispose](): void {
    this.close();
  }

  #event(event: TermEvent): void {
    const options = this.#options;
    switch (event.type) {
      case "key":
        options.onKey?.(webKey(event));
        return;
      case "mouse":
        options.onMouse?.(event);
        return;
      case "paste":
        options.onPaste?.(event);
        return;
      case "resize":
        options.onResize?.({ width: event.w, height: event.h });
        return;
      case "focus":
        options.onFocus?.(event.focused);
        return;
      case "background":
        this.#styles.refresh();
        options.onBackground?.(event.background);
        return;
      case "start":
      case "host":
        return;
    }
  }

  #draw(): void {
    const area = { column: 0, row: 0, width: term.width, height: term.height };
    const screen: Screen = {
      text: (column, row, text, style, left, right) => term.text(column, row, text, style, left, right),
      fill: (column, row, width, height, style) => term.fill(column, row, width, height, style),
      image: termImage,
      resolve: (style) => this.#styles.cell(style),
    };
    this.#options.onDraw?.(createCanvas(screen, area, area));
    term.cursor(this.cursor);
  }
}
