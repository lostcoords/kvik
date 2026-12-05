/** Benchmark scenario: a full screen of styled text with no element. The down key moves each row by one line. */

import { type Style, Terminal } from "kvik:tui";

const words = ["kvik", "frame", "canvas", "quickjs", "render", "terminal", "grid", "cell"];
const styles: readonly Style[] = [{ fg: "#e0a050" }, { fg: "#60b0e0", bold: true }, { fg: "#a0d080", italic: true }];
let offset = 0;

const terminal = await Terminal.open({
  onKey(event) {
    if (event.key !== "ArrowDown") return;
    offset += 1;
    terminal.requestFrame();
  },
  onDraw(canvas) {
    for (let row = 0; row < canvas.height; row += 1) {
      let column = 0;
      for (let word = 0; column < canvas.width; word += 1) {
        const index = row + word + offset;
        column = canvas.text(column, row, `${words[index % words.length]} `, styles[index % styles.length]);
      }
    }
  },
});
