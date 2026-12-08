import type { TermEvent } from "kvik:internal/tui/terminal";
import type { KeyEvent, Style } from "kvik:tui";
import type * as Tui from "../modules/runtime/tui.ts";

type Equal<A, B> = (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2 ? true : false;
type Conforms<Runtime, Declared> = [keyof Runtime] extends [keyof Declared]
  ? [keyof Declared] extends [keyof Runtime]
    ? Runtime extends Declared
      ? true
      : false
    : false
  : false;
function check<_T extends true>(): void {}

check<Conforms<typeof Tui, typeof import("kvik:tui")>>();
check<Equal<KeyEvent, Extract<TermEvent, { type: "key" }>>>();

// @ts-expect-error A color is an index, `#rrggbb`, or `reset`.
const color: Style = { fg: "red" };
void color;
