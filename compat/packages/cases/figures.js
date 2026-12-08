// figures: the symbols.
import figures, { replaceSymbols } from "figures";

console.log(
  figures.tick,
  figures.cross,
  figures.pointer,
  figures.bullet,
  figures.warning,
  figures.ellipsis,
  figures.line,
);
console.log(replaceSymbols("✔ done"), Object.keys(figures).length > 100);
