import type { TermEvent } from "kvik:internal/term";
import type { Areas, KeyEvent, Layout, Rect, Style, StylePatch } from "kvik:tui";
import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check, type Equal } from "../../kvik-core/type-tests/equal.ts";
import type * as Tui from "../modules/runtime/tui.ts";

check<Conforms<typeof Tui, typeof import("kvik:tui")>>();

check<Equal<KeyEvent, Extract<TermEvent, { type: "key" }>>>();

const patch: StylePatch = { fg: null, bold: true, inherits: "title" };
// @ts-expect-error A style has no `null` field.
const style: Style = { fg: null };
// @ts-expect-error A color names the base palette or is an index, `#rrggbb`, or `reset`.
const color: Style = { fg: "red" };
void [patch, style, color];

declare const layout: Layout<readonly [{ readonly length: 1 }, { readonly fill: 1 }]>;
check<Equal<ReturnType<typeof layout.split>, [Rect, Rect]>>();
check<Equal<Areas<readonly { readonly fill: number }[]>, Rect[]>>();
