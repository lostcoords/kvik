/**
 * The terminal interface: `Terminal.open` opens the terminal of a program that draws itself, and the elements, the
 * state objects, and the text helpers describe what it draws. An import of this module opens nothing, so code that does
 * not draw can use the helpers. Coordinates are cells from 0. Text offsets are UTF-16 units, as in JavaScript strings.
 */
declare module "kvik:tui" {
  /** A size in cells. */
  export interface Size {
    readonly width: number;
    readonly height: number;
  }

  /** A cell: its column and its row, both from 0. */
  export interface Point {
    readonly column: number;
    readonly row: number;
  }

  /** A rectangle of cells: its top left cell, and its size. */
  export interface Rect extends Point, Size {}

  /** A steady block, underline, or bar. No shape keeps the shape of the terminal settings. */
  export type CursorShape = "block" | "underline" | "bar";

  /** The cursor: its cell and its shape. */
  export interface Cursor extends Point {
    readonly shape?: CursorShape;
  }

  /** A paste of text into the terminal. */
  export interface PasteEvent {
    readonly type: "paste";
    readonly text: string;
  }

  /** The names of the base palette. Each one has a color for a dark and a light background. */
  export type PaletteColor =
    | "fg"
    | "bg"
    | "surfaceFg"
    | "strongFg"
    | "accent"
    | "accentMuted"
    | "surface"
    | "warn"
    | "danger"
    | "pendingBg"
    | "errorBg"
    | "diffAddBg"
    | "diffDelBg";

  /** A color: a palette index from 0 to 255, `#` and six hex digits, `reset`, or a name of the base palette. */
  export type Color = number | `#${string}` | "reset" | PaletteColor;

  /** A style: the colors and the attributes of a cell. `inherits` names a style group whose fields fill the missing ones. */
  export interface Style {
    readonly fg?: Color;
    readonly bg?: Color;
    /** The color of the underline. It does not turn the underline on. */
    readonly underlineColor?: Color;
    readonly bold?: boolean;
    readonly dim?: boolean;
    readonly italic?: boolean;
    readonly reverse?: boolean;
    readonly underline?: boolean;
    readonly inherits?: string;
  }

  /** A style group name, a style, or a list of style group names and styles. A later item wins per field. */
  export type CanvasStyle = string | Style | readonly (string | Style)[];

  /**
   * What `onDraw` and a `paint` element draw on. Use it only during the draw call that gets it. A draw outside its rect
   * is cut off.
   */
  export interface Canvas extends Size {
    /**
     * Lay out the element tree `tree` in the canvas and draw it, in Rust, in one call, in the order of the tree. The
     * paint elements of the tree then draw on canvases of their rects, over the rest.
     *
     * ```ts
     * canvas.render(
     *   column([
     *     text("kvik", { align: "center" }),
     *     row([box(text(files), { title: "Files", width: 24 }), box(text(log, { scroll }), { title: "Log", grow: 1 })], { gap: 1, grow: 1 }),
     *   ]),
     * );
     * ```
     */
    readonly render: (tree: Element) => void;
    /** Write `text` on one row and return the column after it. */
    readonly text: (column: number, row: number, text: string, style?: CanvasStyle) => number;
    readonly fill: (column: number, row: number, width: number, height: number, style?: CanvasStyle) => void;
    /**
     * Draw `image` in `width` × `height` cells from (`column`, `row`), cut to the canvas. The terminal fits the image in
     * the cells and keeps its aspect; an `image` element takes the rows of that aspect. kitty and Ghostty show the
     * image itself; another terminal with 24-bit color shows half-blocks of two pixels for each cell. Without 24-bit
     * color, for a closed image, and for a live image before its first frame, it draws nothing.
     */
    readonly drawImage: (
      image: ImageBitmap | LiveImage,
      column: number,
      row: number,
      width: number,
      height: number,
    ) => void;
    /** A canvas for a part of this one, cut to this one. */
    readonly region: (column: number, row: number, width: number, height: number) => Canvas;
  }

  /** An image that is decoded once, as the `ImageBitmap` of the web. The terminal keeps it until `close`. */
  export interface ImageBitmap {
    /** The width in pixels, or 0 after `close`. */
    readonly width: number;
    /** The height in pixels, or 0 after `close`. */
    readonly height: number;
    /** Free the image, also in the terminal. A second call does nothing. */
    readonly close: () => void;
  }

  /**
   * An image whose frames the program replaces, for a live pane such as a simulator. With kitty images, a draw scales a frame to the pixels of its cells. A frame
   * fits the cells of the draw before its `update`, so after the pane grows the frame looks soft until the next `update`.
   */
  export interface LiveImage {
    /** The width in pixels of the frame that shows, or 0 before the first frame and after `close`. */
    readonly width: number;
    /** The height in pixels of the frame that shows, or 0 before the first frame and after `close`. */
    readonly height: number;
    /**
     * Decode the image `bytes` (PNG, JPEG, GIF, or WebP) at once as the next frame. The frame before stays on the
     * screen until a draw shows the new one. The promise resolves when a draw showed the frame, or when a newer update
     * replaced it before that, so a loop that waits for it sends no frame faster than the screen shows them. A hidden
     * image draws no frame, so the loop waits too. When `terminal.images` is false, it resolves at once. The promise
     * rejects when the bytes are no image. After `close` it does nothing.
     */
    readonly update: (bytes: Uint8Array) => Promise<void>;
    /** Free the image, also in the terminal. The waiting updates resolve. A second call does nothing. */
    readonly close: () => void;
  }

  /** A range of UTF-16 offsets. `to` is not in the range. */
  export interface OffsetRange {
    readonly from: number;
    readonly to: number;
  }

  /**
   * The source of a segment. A `text` mapping has one source unit for each shown unit, so an offset in the segment
   * maps to `from` plus that offset. A `replacement` stands for its whole source range, such as a list mark for "- ".
   */
  export interface SourceMapping extends OffsetRange {
    readonly kind: "text" | "replacement";
  }

  /** A styled piece of a row. A segment with `copy: false`, such as alignment padding, stays out of a copy. */
  export interface Segment {
    readonly text: string;
    readonly style?: CanvasStyle;
    /** The source of the segment. A layout segment, such as the indent of a wrapped list item, has none. */
    readonly source?: SourceMapping;
    /** The target of the link that the segment belongs to. */
    readonly link?: string;
    readonly copy?: boolean;
  }

  /** One row of rendered text. */
  export interface TextRow {
    readonly segments: readonly Segment[];
    /** The text after this row in a copy: "\n" after a line, " " after a wrap at a space, "" in a split word. */
    readonly join: string;
  }

  /** The kind and the source range of one Markdown block. A code block has its fence language, or "". */
  export type MarkdownBlock = OffsetRange &
    (
      | { readonly kind: "code"; readonly language: string }
      | { readonly kind: "heading" | "paragraph" | "quote" | "rule" | "list" | "table" }
    );

  /**
   * A Markdown text as styled rows. A text that grows through `setText` or `append` parses again only its last two
   * blocks. Calls share the cached rows of a text that changes, so do not change them. A text that stays keeps only its
   * source, and each read parses it. The style groups are `markdown.*`, and the theme of the terminal gives their look. Each source
   * offset indexes `source()`.
   */
  export class Markdown {
    constructor(text?: string);
    /** The source with each "\r\n" and "\r" as "\n". */
    source(): string;
    /** Replace the source. `false` when it is the same. */
    setText(text: string): boolean;
    /** Add `fragment` at the end. A "\r\n" split between two fragments is one line break. */
    append(fragment: string): void;
    /** The blocks in source order. */
    blocks(): readonly MarkdownBlock[];
    /** The rows at `width`, with an empty row between two blocks. */
    rows(width: number): readonly TextRow[];
  }

  /** A fuzzy match: a higher score is a better match, and `ranges` mark the matched letters of the text. */
  export interface FuzzyMatch {
    readonly score: number;
    readonly ranges: readonly OffsetRange[];
  }

  /**
   * The fuzzy match of `query` in `text`, or `undefined` when the letters of `query` do not appear in order. The match
   * ignores case. Consecutive letters and the starts of words score higher. Each range covers whole graphemes. The
   * score values can change between versions; only their order counts.
   */
  export function fuzzyMatch(query: string, text: string): FuzzyMatch | undefined;

  /** A color of a frame cell: a palette index from 0 to 255, or `#` and six lower-case hex digits. */
  export type ScreenColor = number | `#${string}`;

  /** The style of a frame cell: each color that is not the default, and each attribute that is on. */
  export interface CellStyle {
    readonly fg?: ScreenColor;
    readonly bg?: ScreenColor;
    readonly underlineColor?: ScreenColor;
    readonly bold?: true;
    readonly dim?: true;
    readonly italic?: true;
    readonly reverse?: true;
    readonly underline?: true;
  }

  export interface ScreenCell {
    readonly text: string;
    /** The cells of the grapheme. 0 is the second cell of a wide grapheme, with no text. */
    readonly width: 0 | 1 | 2;
    readonly style: CellStyle;
  }

  /** One drawn frame of a test screen: the rows of cells, and the cursor in screen cells. */
  export interface Frame extends Size {
    readonly cells: readonly (readonly ScreenCell[])[];
    readonly cursor: Cursor | undefined;
    /** The window title that the frame gave the terminal, or `undefined` for the title of the shell. */
    readonly title: string | undefined;
  }

  /**
   * The size of an element. `width` and `height` are cells, or a percent of the parent such as `"50%"`; without one,
   * the element takes the cells of its content. `grow` shares the cells that are left in its parent by weight, as
   * `flex-grow`. On the other axis, a child takes its width or height there, else it fills its parent, as
   * `align-items: stretch`.
   */
  export interface ElementSizing {
    readonly width?: number | `${number}%`;
    readonly height?: number | `${number}%`;
    readonly grow?: number;
  }

  export interface TextOptions extends ElementSizing {
    /** Wrap at the width. Without a wrap, each line is a row, cut at the width. The default is `true`. */
    readonly wrap?: boolean;
    /** The first row that shows. The default is 0. */
    readonly scroll?: number;
    /** The default is `left`. */
    readonly align?: "left" | "center" | "right";
    readonly style?: CanvasStyle;
  }

  export interface TextElement extends TextOptions {
    readonly kind: "text";
    readonly content: string;
  }

  export interface StackOptions extends ElementSizing {
    /** The empty cells between two children, as `gap`. The default is 0. */
    readonly gap?: number;
    /** The empty cells around the children, on each side. The default is 0. */
    readonly padding?: number;
  }

  /** Children from top to bottom (`column`) or from left to right (`row`), as `flex-direction`. */
  export interface StackElement extends StackOptions {
    readonly kind: "column" | "row";
    readonly children: readonly Element[];
  }

  /** The characters of a border: `single` ┌─┐, `double` ╔═╗, `rounded` ╭─╮, `heavy` ┏━┓. */
  export type BorderStyle = "single" | "double" | "rounded" | "heavy";

  export interface BoxOptions extends ElementSizing {
    /** The text on the top row, cut to the width. */
    readonly title?: string;
    /** Draw a border. The default is `true`. */
    readonly border?: boolean;
    /** The default is `single`. */
    readonly borderStyle?: BorderStyle;
    /** The empty cells inside the border, on each side. The default is 0. */
    readonly padding?: number;
    /** The style of the fill, the border, and the title. */
    readonly style?: CanvasStyle;
    /** The style of the title, over `style`. */
    readonly titleStyle?: CanvasStyle;
  }

  /** A border and a title around one child. */
  export interface BoxElement extends BoxOptions {
    readonly kind: "box";
    readonly child: Element;
  }

  /** An empty element that takes the cells that are left: `grow` is 1 by default. */
  export interface SpacerElement extends ElementSizing {
    readonly kind: "spacer";
  }

  /** An element that paints itself: after the layout, `draw` gets a canvas of its rect, as a paint worklet of CSS. */
  export interface PaintElement extends ElementSizing {
    readonly kind: "paint";
    readonly draw: (canvas: Canvas) => void;
  }

  /**
   * An image of the terminal: kitty images where the terminal has them, else half-blocks. Without a `height`, it takes
   * the rows of its aspect at its width; without a `width`, the columns of its aspect at
   * its height. The terminal fits the image in its cells and keeps the aspect.
   */
  export interface ImageElement extends ElementSizing {
    readonly kind: "image";
    readonly image: ImageBitmap | LiveImage;
  }

  /** A row of a list with its own style, over the style of the list. */
  export interface ListItem {
    readonly text: string;
    readonly style?: CanvasStyle;
  }

  export interface ListOptions extends ElementSizing {
    /** The selection and the scroll of the list, which the program keeps across frames. */
    readonly state: ListState;
    readonly style?: CanvasStyle;
    /** The style of the selected row, over the style of its item. The default is `{ reverse: true }`. */
    readonly selectedStyle?: CanvasStyle;
  }

  /**
   * A list of items, one row each, that scrolls so its selected item shows. Rust reads only the items that show, so a
   * list of 100,000 items costs what its shown rows cost. Without a `height`, it takes one row for each item.
   */
  export interface ListElement extends ListOptions {
    readonly kind: "list";
    readonly items: readonly (string | ListItem)[];
  }

  /**
   * The selection and the scroll of a list, as the `ListState` of ratatui: the program keeps it, changes
   * `selectedIndex`, and each render cuts `selectedIndex` to the last item, moves `scroll` so the selected item shows,
   * and sets `height` to the rows that show and `length` to the items. The select methods cut the index to the
   * `length` of the last render, so before the first render and on an empty list they select none.
   *
   * ```ts
   * const state = new ListState(0);
   * // onKey: if (state.handleKey(event)) terminal.requestFrame();
   * // onDraw: canvas.render(list(files, { state, grow: 1 }));
   * ```
   */
  export class ListState {
    constructor(selectedIndex?: number);
    /** The index of the selected item, or -1 for none, as `HTMLSelectElement.selectedIndex`. The default is -1. */
    selectedIndex: number;
    /** The index of the first item that shows. */
    scroll: number;
    /** The rows that showed at the last render. */
    height: number;
    /** The items at the last render. */
    length: number;
    /** Select the item of `index`, or none with -1. The next render cuts it to the last item. */
    select(index: number): void;
    /** Select the next item. With no selection, select the first one. */
    selectNext(): void;
    /** Select the previous item. With no selection, select the first one. */
    selectPrevious(): void;
    selectFirst(): void;
    selectLast(): void;
    /** Move the selection for ArrowDown, ArrowUp, Home, End, PageDown, and PageUp. Gives whether the key moved it. */
    handleKey(event: KeyEvent): boolean;
  }

  export interface TextareaOptions extends ElementSizing {
    /** The text that shows while the value is empty. */
    readonly placeholder?: string;
    /** Show the cursor at the caret. The program gives the focus, as it gives the keys. */
    readonly focused?: boolean;
    readonly style?: CanvasStyle;
    /** The default is `{ dim: true }`. */
    readonly placeholderStyle?: CanvasStyle;
    /** The default is `{ reverse: true }`. */
    readonly selectionStyle?: CanvasStyle;
  }

  export interface InputOptions extends TextareaOptions {
    /** `password` shows each grapheme as `•`, as `<input type="password">`. */
    readonly type?: "text" | "password";
  }

  /** One line of text that scrolls so its caret shows, as `<input>`. It takes one row. */
  export interface InputElement extends InputOptions {
    readonly kind: "input";
    readonly state: InputState;
  }

  /** Lines of text that wrap and scroll so the caret shows, as `<textarea>`. Without a `height`, it takes its rows. */
  export interface TextareaElement extends TextareaOptions {
    readonly kind: "textarea";
    readonly state: TextareaState;
  }

  /**
   * The text and the selection of an input, with the names of `HTMLInputElement`: `selectionStart` is at most
   * `selectionEnd`, and the caret is at `selectionStart` when `selectionDirection` is `"backward"`, else at
   * `selectionEnd`. Offsets are UTF-16 units. The program keeps it and gives it the keys; each render moves `scroll` so
   * the caret shows, and sets `width` and `height` to the cells that show.
   *
   * ```ts
   * const name = new InputState();
   * // onKey: if (name.handleKey(event)) terminal.requestFrame();
   * // onDraw: canvas.render(input(name, { placeholder: "Name", focused: true }));
   * ```
   */
  export class InputState {
    constructor(value?: string);
    value: string;
    selectionStart: number;
    selectionEnd: number;
    selectionDirection: "forward" | "backward" | "none";
    /** The first cell (an input) or row (a text area) that shows. */
    scroll: number;
    /** The cells that showed at the last render. */
    width: number;
    height: number;
    setSelectionRange(start: number, end: number, direction?: "forward" | "backward" | "none"): void;
    /** Select the whole value. */
    select(): void;
    /**
     * Replace the text from `start` to `end`, by default the selection, and put the caret after the new text. An input
     * turns each line end into a space. Give it the text of a paste.
     */
    setRangeText(replacement: string, start?: number, end?: number): void;
    /**
     * Edit or move for a key, and give whether the key did: a typed text, Backspace, Delete, ArrowLeft, ArrowRight
     * (with ctrl or alt by word, with shift a selection), Home, End, and the readline keys ctrl+a, ctrl+e, ctrl+w,
     * ctrl+u, ctrl+k, alt+b, alt+f. Enter is the program's, as a submit.
     */
    handleKey(event: KeyEvent): boolean;
  }

  /** The state of a text area: as `InputState`, and Enter adds a line, and ArrowUp and ArrowDown move by rows. */
  export class TextareaState extends InputState {}

  export interface LayersOptions extends ElementSizing {
    /** Where each later layer sits on both axes. The default is `center`. */
    readonly align?: "start" | "center" | "end";
  }

  /**
   * Children on top of each other, as `ZStack` of SwiftUI: the first fills the area, and each later one takes its own
   * `width` and `height` (with only a width, the rows of its content), sits where `align` says, and covers what is below
   * it, as a dialog over a screen. Each later layer draws over the earlier ones, except a `paint` element, which draws
   * after the whole render.
   *
   * ```ts
   * canvas.render(layers([screen, box(input(name, { focused: true }), { title: "Rename", width: 40 })]));
   * ```
   */
  export interface LayersElement extends LayersOptions {
    readonly kind: "layers";
    readonly children: readonly Element[];
  }

  /** A part of a screen. Each frame builds a new tree, and `canvas.render` lays it out and draws it in Rust. */
  export type Element =
    | LayersElement
    | TextElement
    | StackElement
    | BoxElement
    | SpacerElement
    | PaintElement
    | ImageElement
    | ListElement
    | InputElement
    | TextareaElement;

  /** Text that wraps at the width of its rect. Rust wraps and measures it. */
  export function text(content: string, options?: TextOptions): TextElement;
  /** Children from top to bottom, as `flex-direction: column`. */
  export function column(children: readonly Element[], options?: StackOptions): StackElement;
  /** Children from left to right, as `flex-direction: row`. */
  export function row(children: readonly Element[], options?: StackOptions): StackElement;
  /** A border and a title around `child`. */
  export function box(child: Element, options?: BoxOptions): BoxElement;
  /** An empty element that takes the cells that are left. An empty box is `box(spacer(), options)`. */
  export function spacer(options?: ElementSizing): SpacerElement;
  /** An element that draws `bitmap`, from `terminal.createImageBitmap` or `terminal.createLiveImage`. */
  export function image(bitmap: ImageBitmap | LiveImage, options?: ElementSizing): ImageElement;
  /** A list of `items`, one row each, that shows its selected item. */
  export function list(items: readonly (string | ListItem)[], options: ListOptions): ListElement;
  /** One line of text that the program edits through `state`, as `<input>`. */
  export function input(state: InputState, options?: InputOptions): InputElement;
  /** Lines of text that the program edits through `state`, as `<textarea>`. */
  export function textarea(state: TextareaState, options?: TextareaOptions): TextareaElement;
  /** Children on top of each other: a dialog over a screen. */
  export function layers(children: readonly Element[], options?: LayersOptions): LayersElement;
  /** An element that paints itself on a canvas of its rect. */
  export function paint(draw: (canvas: Canvas) => void, options?: ElementSizing): PaintElement;

  /**
   * A key of `Terminal`, with the names of the web: `key` is `"ArrowUp"`, `"Escape"`, `"Enter"`, `"F1"`, or the
   * character that the key types, such as `"a"` or `"A"`. With ctrl or alt, a key types no text, and `key` is its
   * character. The kitty keyboard protocol adds `superKey`, `hyperKey`, and `"F25"` to `"F35"`.
   */
  export interface KeyEvent {
    readonly type: "key";
    readonly key: string;
    /** The text that the key types, else "". */
    readonly text: string;
    readonly ctrlKey: boolean;
    readonly altKey: boolean;
    readonly shiftKey: boolean;
    readonly metaKey: boolean;
    readonly superKey: boolean;
    readonly hyperKey: boolean;
  }

  /**
   * A mouse event of `Terminal`, with the names of the web `MouseEvent` and `WheelEvent`, in cells of the screen.
   * `button` is the button that went down or up: 0 left, 1 middle, 2 right, 3 back, 4 forward; it is 0 for a move and a
   * wheel. `buttons` holds the bit of the held button: 1 left, 2 right, 4 middle, 8 back, 16 forward. A move with a held
   * button is a drag. A wheel moves by one row or column: `deltaY` is -1 up and 1 down, `deltaX` -1 left and 1 right.
   * A terminal reports only shift, alt, and ctrl with a mouse event.
   */
  export interface MouseEvent extends Point {
    readonly type: "mousedown" | "mouseup" | "mousemove" | "wheel";
    readonly button: number;
    readonly buttons: number;
    readonly deltaX: number;
    readonly deltaY: number;
    readonly ctrlKey: boolean;
    readonly altKey: boolean;
    readonly shiftKey: boolean;
    readonly metaKey: boolean;
  }

  /** The callbacks of `Terminal.open`. Each one is optional. An input batch calls them, then draws one frame. */
  export interface TerminalOptions {
    readonly onKey?: (event: KeyEvent) => void;
    /** A move with no held button draws no frame by itself: a program that shows it calls `requestFrame`. */
    readonly onMouse?: (event: MouseEvent) => void;
    readonly onPaste?: (event: PasteEvent) => void;
    /** The terminal has a new size. The next frame draws each cell. */
    readonly onResize?: (size: Size) => void;
    /** The terminal window got or lost the focus. */
    readonly onFocus?: (focused: boolean) => void;
    /** The terminal background changed between dark and light. */
    readonly onBackground?: (background: "dark" | "light") => void;
    /** Draw a frame: the frame loop blanks the grid, calls it with a canvas of the whole screen, and writes the changed cells. */
    readonly onDraw?: (canvas: Canvas) => void;
  }

  /**
   * The terminal of a program that draws itself, as the `Terminal` of ratatui. `Terminal.open` opens it: raw mode, the
   * alternate screen, and the input. kvik binds no key: the program gives its user a way out, such as `q` in `onKey`.
   * `close`, the end of the program, an `exit`, a fault, a panic, and an ending signal restore the terminal.
   *
   * ```ts
   * let count = 0;
   * using terminal = await Terminal.open({
   *   onKey(event) {
   *     if (event.key === "q") terminal.close();
   *     if (event.key === "ArrowUp") count += 1;
   *     terminal.requestFrame();
   *   },
   *   onDraw(canvas) {
   *     canvas.text(0, 0, `Count: ${count}`);
   *   },
   * });
   * ```
   */
  export interface Terminal extends Disposable {
    /** The size now, in cells. */
    readonly size: Size;
    /** The background of the terminal now. */
    readonly background: "dark" | "light";
    /** Whether the terminal shows 24-bit colors. */
    readonly truecolor: boolean;
    /** Whether `Canvas.drawImage` draws. */
    readonly images: boolean;
    /** The window title, or "" for the title of the shell, as `document.title`. The default is "". */
    title: string;
    /** The cursor of the next frames, in cells of the screen, or `null` for no cursor. The default is `null`. */
    cursor: Cursor | null;
    /** Ask for a frame in `delay` milliseconds. Many asks give one frame, at most 60 a second. */
    readonly requestFrame: (delay?: number) => void;
    /** Send `text` to the clipboard of the terminal. */
    readonly copy: (text: string) => void;
    /**
     * Read the image of `bytes` (PNG, JPEG, GIF, or WebP), as `createImageBitmap` of the web. The size comes from the
     * header at once; the first draw decodes the image, and a later frame shows it. Rejects when the bytes are no image.
     */
    readonly createImageBitmap: (bytes: Uint8Array) => Promise<ImageBitmap>;
    /** A live image with no frame yet: each `update` shows a new frame. */
    readonly createLiveImage: () => LiveImage;
    /** Give the terminal to the shell until the shell resumes the program, as ctrl+z in a shell. */
    readonly suspend: () => void;
    /** Restore the terminal, then write `text` to stdout. The program goes on. A second call does nothing. */
    readonly close: (text?: string) => void;
  }

  /** `Terminal` has no public constructor: `Terminal.open` makes one. */
  export const Terminal: {
    /**
     * Open the terminal of the process. The open waits for the answers of the terminal to its probe, up to 1 s, and the
     * program goes on meanwhile. Rejects when the terminal is open already, or when the runtime has no terminal.
     */
    readonly open: (options?: TerminalOptions) => Promise<Terminal>;
    readonly prototype: Terminal;
  };

  /** The cells of `text`. */
  export function measure(text: string): number;
  /** The milliseconds between two frames of `spinner`. */
  export const SPINNER_INTERVAL: number;
  /**
   * The frame of a spinner `elapsed` milliseconds after its start. Draw again each `SPINNER_INTERVAL` to animate it:
   * `text(spinner(performance.now() - start))` and `terminal.requestFrame(SPINNER_INTERVAL)` in `onDraw`.
   */
  export function spinner(elapsed: number): string;
  /**
   * The UTF-16 offset, the UTF-16 length, and the cells of each grapheme of `text`, three numbers each: grapheme `n` is
   * at `3 * n`. The packed form keeps a long text fast; an object for each grapheme costs about 15 times more.
   */
  export function graphemes(text: string): Int32Array;
  /** The UTF-16 length of the longest grapheme prefix of `text` that fits in `cells`. */
  export function fit(text: string, cells: number): number;
  /** `text` in at most `width` cells. A cut text ends with `…`, inside `width`. A `width` of 0 or less gives `""`. */
  export function truncate(text: string, width: number): string;
  /** One row of `wrap`: the UTF-16 range of the row in the text, and `soft` when a wrap ends it, not a line end. */
  export interface WrappedRow {
    readonly start: number;
    readonly end: number;
    readonly soft: boolean;
  }

  /**
   * The rows of `text` at `width` cells. A line end ends a row. A soft break comes after the last space when the text
   * from that space fits, else before the grapheme that does not fit. A tab counts as a space. With `head`, only the
   * first `head` rows stay.
   */
  export function wrap(text: string, width: number, head?: number): WrappedRow[];
}
