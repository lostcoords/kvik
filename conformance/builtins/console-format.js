// The string, JSON, and object specifiers of console.log.
console.log("%s is %s and %i, %f", "Bob", "old", 42.9, "1.5");
console.log("%j %O", { a: 1 }, { b: { c: {} } });
console.log("%s", { a: 1 }, "extra", 5);
console.log("%s %s", "only");
console.log("100%", "done");
console.log("%%s", "x");
console.log("%c styled", "color: red");
console.log("%s", null, undefined, 1n, Symbol("s"), -0, () => 1);
console.log();
console.log("");
console.log(1, "a", [2], { x: 3 });
console.log("a\nb", "c\td");
