// strip-ansi: remove the escape codes of a string.
import stripAnsi from "strip-ansi";

console.log(
  JSON.stringify(
    stripAnsi("\u001b[4mu\u001b[0m \u001b[1;31mbold red\u001b[m \u001b]8;;https://a.com\u0007link\u001b]8;;\u0007"),
  ),
);
