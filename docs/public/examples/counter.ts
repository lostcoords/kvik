import { Terminal } from "kvik:tui";

let count = 0;
const terminal = await Terminal.open({
  onKey(event) {
    if (
      event.key === "q" ||
      (event.ctrlKey && event.key === "c")
    ) {
      terminal.close();
      return;
    }

    if (event.key === "ArrowUp") count += 1;
    if (event.key === "ArrowDown") count -= 1;
    terminal.requestFrame();
  },
  onDraw(canvas) {
    canvas.text(2, 1, `Count: ${count}`);
    canvas.text(2, 3, "↑↓ to change, q to quit");
  },
});
