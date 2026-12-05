// debug: namespaces, enabling, and the output to a custom log function.
import createDebug from "debug";

const lines = [];
createDebug.enable("app:*,-app:skip");
createDebug.formatArgs = function (args) {
  args[0] = `${this.namespace} ${args[0]}`;
};
const one = createDebug("app:one");
one.log = (...args) => lines.push(args.join(" "));
one("hello %s %d %o", "x", 5, { a: 1 });
const skipped = createDebug("app:skip");
skipped.log = (...args) => lines.push(args.join(" "));
skipped("never");
console.log(JSON.stringify(lines), one.enabled, skipped.enabled, createDebug.enabled("other"));
