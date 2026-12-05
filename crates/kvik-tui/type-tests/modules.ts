import type { TermEvent } from "kvik:internal/term";
import type { KeyEvent, Style } from "kvik:tui";
import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check, type Equal } from "../../kvik-core/type-tests/equal.ts";
import type * as Tui from "../modules/runtime/tui.ts";

check<Conforms<typeof Tui, typeof import("kvik:tui")>>();

check<Equal<KeyEvent, Extract<TermEvent, { type: "key" }>>>();

// @ts-expect-error A color names the base palette or is an index, `#rrggbb`, or `reset`.
const color: Style = { fg: "red" };
void color;
