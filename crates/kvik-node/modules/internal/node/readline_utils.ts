/**
 * The helpers of `node:readline`, as `lib/internal/readline/utils.js` of Node 26 has them: the control sequences, the
 * length of a character, and `emitKeys`, which turns the characters of a terminal into `keypress` events.
 */

/** The first code point that takes two UTF-16 units. */
const UTF16_SURROGATE_THRESHOLD = 0x1_00_00;

export const ESCAPE = "\x1b";

/** The control sequence `ESC [` and its parameters. */
export const csi = (text: string): string => `${ESCAPE}[${text}`;

export const CLEAR_TO_LINE_BEGINNING = csi("1K");
export const CLEAR_TO_LINE_END = csi("0K");
export const CLEAR_LINE = csi("2K");
export const CLEAR_SCREEN_DOWN = csi("0J");

/** The VT and ANSI escape sequences, as `stripVTControlCharacters` of Node 26 finds them. */
const VT_CONTROL =
  // biome-ignore lint/suspicious/noControlCharactersInRegex: the escape sequences of a terminal start with control characters.
  /(?:\u001B\][\s\S]*?(?:\u0007|\u001B\u005C|\u009C))|[\u001B\u009B][[\]()#;?]*(?:\d{1,4}(?:[;:]\d{0,4})*)?[\dA-PR-TZcf-nq-uy=><~]/g;

/** `text` without its VT and ANSI escape sequences: each starts with ESC or CSI. */
export const stripVTControl = (text: string): string =>
  text.includes("\u001B") || text.includes("\u009B") ? text.replace(VT_CONTROL, "") : text;

/** The UTF-16 units of the character before `index` in `text`. */
export function charLengthLeft(text: string, index: number): number {
  if (index <= 0) return 0;
  if (
    (index > 1 && (text.codePointAt(index - 2) as number) >= UTF16_SURROGATE_THRESHOLD) ||
    (text.codePointAt(index - 1) as number) >= UTF16_SURROGATE_THRESHOLD
  ) {
    return 2;
  }
  return 1;
}

/** The UTF-16 units of the character at `index` in `text`. */
export function charLengthAt(text: string, index: number): number {
  if (text.length <= index) return 1;
  return (text.codePointAt(index) as number) >= UTF16_SURROGATE_THRESHOLD ? 2 : 1;
}

/** A key of a terminal, as the `keypress` event of Node gives it. */
export interface Key {
  sequence: string | null;
  name: string | undefined;
  ctrl: boolean;
  meta: boolean;
  shift: boolean;
  code?: string;
}

/** The names of the codes of `ESC [` and `ESC O` sequences, with the modifier that a code implies. */
const KEY_NAMES: Record<string, [string, ("shift" | "ctrl")?]> = {
  "[P": ["f1"],
  "[Q": ["f2"],
  "[R": ["f3"],
  "[S": ["f4"],
  OP: ["f1"],
  OQ: ["f2"],
  OR: ["f3"],
  OS: ["f4"],
  "[11~": ["f1"],
  "[12~": ["f2"],
  "[13~": ["f3"],
  "[14~": ["f4"],
  "[200~": ["paste-start"],
  "[201~": ["paste-end"],
  "[[A": ["f1"],
  "[[B": ["f2"],
  "[[C": ["f3"],
  "[[D": ["f4"],
  "[[E": ["f5"],
  "[15~": ["f5"],
  "[17~": ["f6"],
  "[18~": ["f7"],
  "[19~": ["f8"],
  "[20~": ["f9"],
  "[21~": ["f10"],
  "[23~": ["f11"],
  "[24~": ["f12"],
  "[A": ["up"],
  "[B": ["down"],
  "[C": ["right"],
  "[D": ["left"],
  "[E": ["clear"],
  "[F": ["end"],
  "[H": ["home"],
  OA: ["up"],
  OB: ["down"],
  OC: ["right"],
  OD: ["left"],
  OE: ["clear"],
  OF: ["end"],
  OH: ["home"],
  "[1~": ["home"],
  "[2~": ["insert"],
  "[3~": ["delete"],
  "[4~": ["end"],
  "[5~": ["pageup"],
  "[6~": ["pagedown"],
  "[[5~": ["pageup"],
  "[[6~": ["pagedown"],
  "[7~": ["home"],
  "[8~": ["end"],
  "[a": ["up", "shift"],
  "[b": ["down", "shift"],
  "[c": ["right", "shift"],
  "[d": ["left", "shift"],
  "[e": ["clear", "shift"],
  "[2$": ["insert", "shift"],
  "[3$": ["delete", "shift"],
  "[5$": ["pageup", "shift"],
  "[6$": ["pagedown", "shift"],
  "[7$": ["home", "shift"],
  "[8$": ["end", "shift"],
  Oa: ["up", "ctrl"],
  Ob: ["down", "ctrl"],
  Oc: ["right", "ctrl"],
  Od: ["left", "ctrl"],
  Oe: ["clear", "ctrl"],
  "[2^": ["insert", "ctrl"],
  "[3^": ["delete", "ctrl"],
  "[5^": ["pageup", "ctrl"],
  "[6^": ["pagedown", "ctrl"],
  "[7^": ["home", "ctrl"],
  "[8^": ["end", "ctrl"],
  "[Z": ["tab", "shift"],
};

/** Something that emits events, such as the input stream of a terminal. */
interface Emitter {
  emit: (name: string, ...args: unknown[]) => boolean;
}

/**
 * Parse the characters of a terminal, one for each `next`, and emit a `keypress` with the character and its key for
 * each key, as `emitKeys` of Node. A broken escape sequence emits nothing.
 *
 * @param stream The emitter of the `keypress` events.
 */
export function* emitKeys(stream: Emitter): Generator<void, never, string> {
  while (true) {
    let ch = yield;
    let s = ch;
    let escaped = false;
    const key: Key = { sequence: null, name: undefined, ctrl: false, meta: false, shift: false };
    if (ch === ESCAPE) {
      escaped = true;
      s += ch = yield;
      if (ch === ESCAPE) s += ch = yield;
    }
    if (escaped && (ch === "O" || ch === "[")) {
      let code = ch;
      let modifier = 0;
      if (ch === "O") {
        s += ch = yield;
        if (ch >= "0" && ch <= "9") {
          modifier = (Number(ch) >> 0) - 1;
          s += ch = yield;
        }
        code += ch;
      } else {
        s += ch = yield;
        if (ch === "[") {
          code += ch;
          s += ch = yield;
        }
        const cmdStart = s.length - 1;
        if (ch >= "0" && ch <= "9") {
          s += ch = yield;
          if (ch >= "0" && ch <= "9") {
            s += ch = yield;
            if (ch >= "0" && ch <= "9") s += ch = yield;
          }
        }
        if (ch === ";") {
          s += ch = yield;
          if (ch >= "0" && ch <= "9") s += yield;
        }
        const cmd = s.slice(cmdStart);
        const numbered = /^(?:(\d\d?)(?:;(\d))?([~^$])|(\d{3}~))$/.exec(cmd);
        const lettered = numbered ? null : /^((\d;)?(\d))?([A-Za-z])$/.exec(cmd);
        if (numbered) {
          if (numbered[4]) code += numbered[4];
          else {
            code += (numbered[1] as string) + (numbered[3] as string);
            modifier = Number(numbered[2] || 1) - 1;
          }
        } else if (lettered) {
          code += lettered[4];
          modifier = Number(lettered[3] || 1) - 1;
        } else {
          code += cmd;
        }
      }
      key.ctrl = !!(modifier & 4);
      key.meta = !!(modifier & 10);
      key.shift = !!(modifier & 1);
      key.code = code;
      const named = KEY_NAMES[code];
      key.name = named ? named[0] : "undefined";
      if (named?.[1]) key[named[1]] = true;
    } else if (ch === "\r") {
      key.name = "return";
      key.meta = escaped;
    } else if (ch === "\n") {
      key.name = "enter";
      key.meta = escaped;
    } else if (ch === "\t") {
      key.name = "tab";
      key.meta = escaped;
    } else if (ch === "\b" || ch === "\x7f") {
      key.name = "backspace";
      key.meta = escaped;
    } else if (ch === ESCAPE) {
      key.name = "escape";
      key.meta = escaped;
    } else if (ch === " ") {
      key.name = "space";
      key.meta = escaped;
    } else if (!escaped && ch <= "\x1a") {
      key.name = String.fromCharCode(ch.charCodeAt(0) + "a".charCodeAt(0) - 1);
      key.ctrl = true;
    } else if (/^[0-9A-Za-z]$/.test(ch)) {
      key.name = ch.toLowerCase();
      key.shift = /^[A-Z]$/.test(ch);
      key.meta = escaped;
    } else if (escaped) {
      key.name = ch.length ? undefined : "escape";
      key.meta = true;
    }
    key.sequence = s;
    if (s.length !== 0 && (key.name !== undefined || escaped)) {
      stream.emit("keypress", escaped ? undefined : s, key);
    } else if (charLengthAt(s, 0) === s.length) {
      stream.emit("keypress", s, key);
    }
  }
}

/** The longest prefix of all `strings`. */
export function commonPrefix(strings: readonly string[]): string {
  if (strings.length === 0) return "";
  if (strings.length === 1) return strings[0] as string;
  const sorted = strings.toSorted();
  const min = sorted[0] as string;
  const max = sorted[sorted.length - 1] as string;
  for (let index = 0; index < min.length; index++) {
    if (min[index] !== max[index]) return min.slice(0, index);
  }
  return min;
}
