/**
 * `InputState` and `TextareaState` of `kvik:tui`: the text, the selection, and the edits of an input and of a text area,
 * with the names of `HTMLInputElement` and `HTMLTextAreaElement`. The program keeps the state and gives it the keys;
 * the render draws it and moves its scroll.
 */

import { fit, graphemes, measure, wrap } from "kvik:internal/tui/text";
import type { TerminalKeyEvent } from "kvik:tui";

type Direction = "forward" | "backward" | "none";

/** The UTF-16 offset of the grapheme boundary before `offset` in `text`, or 0. */
function previousBoundary(text: string, offset: number): number {
  const triples = graphemes(text);
  let boundary = 0;
  for (let at = 0; at < triples.length && (triples[at] as number) < offset; at += 3) boundary = triples[at] as number;
  return boundary;
}

/** The UTF-16 offset of the grapheme boundary after `offset` in `text`, or its length. */
function nextBoundary(text: string, offset: number): number {
  const triples = graphemes(text);
  for (let at = 0; at < triples.length; at += 3) {
    const end = (triples[at] as number) + (triples[at + 1] as number);
    if (end > offset) return end;
  }
  return text.length;
}

/** The start of the word before `offset`: the spaces before it, then the letters. */
function wordBefore(text: string, offset: number): number {
  let at = offset;
  while (at > 0 && /\s/.test(text[at - 1] as string)) at -= 1;
  while (at > 0 && !/\s/.test(text[at - 1] as string)) at -= 1;
  return at;
}

/** The end of the word after `offset`: the spaces after it, then the letters. */
function wordAfter(text: string, offset: number): number {
  let at = offset;
  while (at < text.length && /\s/.test(text[at] as string)) at += 1;
  while (at < text.length && !/\s/.test(text[at] as string)) at += 1;
  return at;
}

export class InputState {
  value: string;
  selectionStart: number;
  selectionEnd: number;
  selectionDirection: Direction = "none";
  scroll = 0;
  width = 0;
  height = 0;

  constructor(value = "") {
    this.value = value;
    this.selectionStart = value.length;
    this.selectionEnd = value.length;
  }

  setSelectionRange(start: number, end: number, direction: Direction = "none"): void {
    const length = this.value.length;
    const from = Math.max(0, Math.min(start, length));
    this.selectionStart = from;
    this.selectionEnd = Math.max(from, Math.min(end, length));
    this.selectionDirection = direction;
  }

  select(): void {
    this.setSelectionRange(0, this.value.length, "forward");
  }

  setRangeText(replacement: string, start = this.selectionStart, end = this.selectionEnd): void {
    const text = this.clean(replacement);
    this.value = this.value.slice(0, start) + text + this.value.slice(end);
    const caret = start + text.length;
    this.setSelectionRange(caret, caret);
  }

  handlePaste(text: string): void {
    this.setRangeText(text);
  }

  handleKey(event: TerminalKeyEvent): boolean {
    const extend = event.shiftKey;
    const word = event.ctrlKey || event.altKey;
    const caret = this.#caret();
    if (event.ctrlKey && !event.altKey) {
      switch (event.key) {
        case "a":
          return this.#move(this.lineStart(caret), extend);
        case "e":
          return this.#move(this.lineEnd(caret), extend);
        case "w":
          return this.#delete(wordBefore(this.value, caret), caret);
        case "u":
          return this.#delete(this.lineStart(caret), caret);
        case "k":
          return this.#delete(caret, this.lineEnd(caret));
      }
    }
    if (event.altKey && !event.ctrlKey && (event.key === "b" || event.key === "f")) {
      return this.#move(event.key === "b" ? wordBefore(this.value, caret) : wordAfter(this.value, caret), extend);
    }
    switch (event.key) {
      case "ArrowLeft":
        if (!extend && this.selectionStart !== this.selectionEnd) return this.#move(this.selectionStart, false);
        return this.#move(word ? wordBefore(this.value, caret) : previousBoundary(this.value, caret), extend);
      case "ArrowRight":
        if (!extend && this.selectionStart !== this.selectionEnd) return this.#move(this.selectionEnd, false);
        return this.#move(word ? wordAfter(this.value, caret) : nextBoundary(this.value, caret), extend);
      case "Home":
        return this.#move(this.lineStart(caret), extend);
      case "End":
        return this.#move(this.lineEnd(caret), extend);
      case "Backspace":
        if (this.selectionStart !== this.selectionEnd) return this.#delete(this.selectionStart, this.selectionEnd);
        return this.#delete(word ? wordBefore(this.value, caret) : previousBoundary(this.value, caret), caret);
      case "Delete":
        if (this.selectionStart !== this.selectionEnd) return this.#delete(this.selectionStart, this.selectionEnd);
        return this.#delete(caret, word ? wordAfter(this.value, caret) : nextBoundary(this.value, caret));
    }
    if (event.text !== "" && !event.ctrlKey && !event.altKey && !event.metaKey) {
      this.setRangeText(event.text);
      return true;
    }
    return false;
  }

  /** The text of `replacement` as this state keeps it: an input keeps one line. */
  protected clean(replacement: string): string {
    return replacement.replace(/\r\n|\r|\n/g, " ");
  }

  /** The start of the line of `offset`. */
  protected lineStart(offset: number): number {
    return this.value.lastIndexOf("\n", offset - 1) + 1;
  }

  /** The end of the line of `offset`. */
  protected lineEnd(offset: number): number {
    const end = this.value.indexOf("\n", offset);
    return end === -1 ? this.value.length : end;
  }

  #caret(): number {
    return this.selectionDirection === "backward" ? this.selectionStart : this.selectionEnd;
  }

  #anchor(): number {
    return this.selectionDirection === "backward" ? this.selectionEnd : this.selectionStart;
  }

  /** Put the caret at `target`. With `extend`, the selection grows from its anchor to it. */
  protected moveCaret(target: number, extend: boolean): boolean {
    return this.#move(target, extend);
  }

  /** The caret: the end of the selection on the side of its direction. */
  protected caret(): number {
    return this.#caret();
  }

  #move(target: number, extend: boolean): boolean {
    if (!extend) {
      this.setSelectionRange(target, target);
      return true;
    }
    const anchor = this.#anchor();
    if (target < anchor) this.setSelectionRange(target, anchor, "backward");
    else this.setSelectionRange(anchor, target, target === anchor ? "none" : "forward");
    return true;
  }

  #delete(from: number, to: number): boolean {
    if (from === to) return true;
    this.value = this.value.slice(0, from) + this.value.slice(to);
    this.setSelectionRange(from, from);
    return true;
  }
}

export class TextareaState extends InputState {
  override handleKey(event: TerminalKeyEvent): boolean {
    const plain = !event.ctrlKey && !event.altKey && !event.metaKey;
    if (event.key === "Enter" && plain) {
      this.setRangeText("\n");
      return true;
    }
    if ((event.key === "ArrowUp" || event.key === "ArrowDown") && plain) {
      return this.moveCaret(this.#vertical(event.key === "ArrowUp" ? -1 : 1), event.shiftKey);
    }
    return super.handleKey(event);
  }

  protected override clean(replacement: string): string {
    return replacement.replace(/\r\n|\r/g, "\n");
  }

  /** The offset one row up (-1) or down (1) from the caret, at the same cell, in the rows of the last render. */
  #vertical(direction: -1 | 1): number {
    const caret = this.caret();
    const packed = wrap(this.value, Math.max(1, this.width));
    const rows: [number, number][] = [];
    for (let at = 0; at < packed.length; at += 3) rows.push([packed[at] as number, packed[at + 1] as number]);
    let row = 0;
    while (row + 1 < rows.length && (rows[row + 1] as [number, number])[0] <= caret) row += 1;
    const target = rows[row + direction];
    if (target === undefined) return direction === -1 ? 0 : this.value.length;
    const column = measure(this.value.slice((rows[row] as [number, number])[0], caret));
    return target[0] + fit(this.value.slice(target[0], target[1]), column);
  }
}
