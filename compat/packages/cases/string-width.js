// string-width: the columns of strings.
import stringWidth from "string-width";

console.log(
  stringWidth("abc"),
  stringWidth("古池"),
  stringWidth("\u001b[31mred\u001b[39m"),
  stringWidth("😀"),
  stringWidth("é"),
  stringWidth(""),
);
