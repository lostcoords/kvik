/**
 * The `Terminal` of `kvik:tui`: the terminal of a program that draws itself. It opens the terminal, gives each event to
 * its callback, with the key events that Rust makes in the shape of the web, and calls `onDraw` with a canvas of the
 * whole screen at each frame. An event batch draws at once; `requestFrame` asks for a later frame.
 */

import { createCanvas } from "kvik:internal/tui/canvas";
import { ImageBitmap, LiveImage } from "kvik:internal/tui/image";
import {
  termBackground,
  termCopy,
  termCreateImage,
  termCreateLiveImage,
  termCursor,
  termImages,
  termOpen,
  termQuit,
  termRequestFrame,
  termRun,
  termSize,
  termSuspend,
  termTitle,
  termTruecolor,
} from "kvik:internal/tui/native";
import { Styles } from "kvik:internal/tui/styles";
import type { Cursor, KeyEvent, MouseEvent, PasteEvent, Size, TerminalOptions } from "kvik:tui";

/** An event of the frame loop. */
export type TermEvent =
  | KeyEvent
  | MouseEvent
  | PasteEvent
  | { readonly type: "resize"; readonly w: number; readonly h: number }
  | { readonly type: "focus"; readonly focused: boolean }
  | { readonly type: "background"; readonly background: "dark" | "light" };

/** Only `Terminal.open` makes a `Terminal`. */
const OPENING = Symbol("opening");

export class Terminal implements Disposable {
  readonly #options: TerminalOptions;
  readonly #styles: Styles;
  #title = "";
  #closed = false;
  /** The cursor of the next frames, or `null` for no cursor. */
  cursor: Cursor | null = null;

  /**
   * Open the terminal of the process, and give each event to the callbacks of `options`.
   *
   * @param options The callbacks.
   * @returns The open terminal.
   */
  static async open(options: TerminalOptions = {}): Promise<Terminal> {
    await termOpen();
    const terminal = new Terminal(OPENING, options);
    termRun(
      (event) => terminal.#event(event as TermEvent),
      () => terminal.#draw(),
    );
    return terminal;
  }

  private constructor(key: typeof OPENING, options: TerminalOptions) {
    if (key !== OPENING) throw new TypeError("Illegal constructor: use Terminal.open");
    this.#options = options;
    this.#styles = new Styles(termTruecolor());
  }

  get size(): Size {
    const size = termSize();
    return { width: size[0], height: size[1] };
  }

  get background(): "dark" | "light" {
    return termBackground();
  }

  get truecolor(): boolean {
    return termTruecolor();
  }

  get images(): boolean {
    return termImages();
  }

  get title(): string {
    return this.#title;
  }

  set title(title: string) {
    this.#title = title;
    termTitle(title === "" ? undefined : title.toWellFormed());
  }

  requestFrame(delay = 0): void {
    termRequestFrame(delay);
  }

  copy(text: string): void {
    termCopy(text.toWellFormed());
  }

  async createImageBitmap(bytes: Uint8Array): Promise<ImageBitmap> {
    const created = await termCreateImage(bytes);
    return new ImageBitmap(created.id, created.width, created.height);
  }

  createLiveImage(): LiveImage {
    return new LiveImage(termCreateLiveImage());
  }

  suspend(): void {
    termSuspend();
  }

  close(text?: string): void {
    if (this.#closed) return;
    this.#closed = true;
    termQuit(text);
  }

  [Symbol.dispose](): void {
    this.close();
  }

  #event(event: TermEvent): void {
    const options = this.#options;
    switch (event.type) {
      case "key":
        options.onKey?.(event);
        return;
      case "mousedown":
      case "mouseup":
      case "mousemove":
      case "wheel":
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
        options.onBackground?.(event.background);
        return;
    }
  }

  #draw(): void {
    const size = termSize();
    const area = { column: 0, row: 0, width: size[0], height: size[1] };
    termCursor(this.cursor ?? undefined);
    this.#options.onDraw?.(createCanvas(this.#styles, area, area));
  }
}
