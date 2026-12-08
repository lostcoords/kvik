// wrap-ansi: wrap text at a width.
import wrapAnsi from "wrap-ansi";

console.log(wrapAnsi("The quick brown fox jumps over the lazy dog", 15));
console.log(JSON.stringify(wrapAnsi("\u001b[31mred text that wraps\u001b[39m", 8, { hard: true })));
console.log(wrapAnsi("averyveryverylongword", 8, { hard: true }));
