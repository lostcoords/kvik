/** Benchmark scenario: a full screen of styled text with no widget. The down key moves each row by one line. */

import { run, type Style } from "kvik:tui";

const words = ["kvik", "frame", "canvas", "quickjs", "render", "terminal", "grid", "cell"];
const styles: readonly Style[] = [{ fg: "#e0a050" }, { fg: "#60b0e0", bold: true }, { fg: "#a0d080", italic: true }];
let offset = 0;

const tui = run();
tui.setMain(() => ({
  draw: (canvas) => {
    for (let row = 0; row < canvas.height; row += 1) {
      let column = 0;
      for (let word = 0; column < canvas.width; word += 1) {
        const index = row + word + offset;
        column = canvas.text(column, row, `${words[index % words.length]} `, styles[index % styles.length]);
      }
    }
  },
  onKey: (event) => {
    if (event.code !== "down") return false;
    offset += 1;
    return true;
  },
}));
