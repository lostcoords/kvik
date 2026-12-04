/** Benchmark scenario: typing in a multiline `TextEditor` that fills the screen. Run it with `--input type`. */

import { run, TextEditor } from "kvik:tui";

const editor = new TextEditor({ multiline: true, role: "composer" });

const tui = run();
tui.setMain(() => ({
  layout: (size) => [{ view: editor, rect: { column: 0, row: 0, width: size.width, height: size.height } }],
  draw: () => {},
}));
// A view takes the focus only after its first layout, so the focus waits for the first frame.
setTimeout(() => tui.focus(editor), 0);
