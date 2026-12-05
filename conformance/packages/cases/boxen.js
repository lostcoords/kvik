// boxen: draw a box around text.
import boxen from "boxen";

console.log(boxen("hello", { padding: 1 }));
console.log(boxen("title\nbox", { title: "T", borderStyle: "double", margin: 0 }));
