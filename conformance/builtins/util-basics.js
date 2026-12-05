// node:util: format, inspect, promisify, types.
import util, {
  format,
  inspect,
  isDeepStrictEqual,
  parseArgs,
  promisify,
  stripVTControlCharacters,
  styleText,
  types,
} from "node:util";

console.log(format("%s:%d:%j", "a", 1, { b: 2 }), format("x", 1, { y: 2 }), format("%o", [1]));
console.log(
  inspect({ a: { b: { c: { d: 1 } } } }, { depth: 0 }),
  inspect("str"),
  inspect([1, [2, [3, [4]]]], false, null),
);
console.log(
  inspect({ a: 1, b: "x" }, { compact: false, breakLength: 20 }),
  inspect(new Map([[1, 2]]), { showHidden: false }),
);
const read = promisify((name, callback) =>
  setTimeout(() => callback(name === "bad" ? new Error("bad") : null, `hello ${name}`), 1),
);
console.log(await read("you"));
await read("bad").catch((error) => console.log(error.message));
console.log(
  types.isPromise(Promise.resolve()),
  types.isRegExp(/x/),
  types.isDate(new Date()),
  types.isMap(new Map()),
  types.isTypedArray(new Uint8Array()),
);
console.log(isDeepStrictEqual({ a: [1] }, { a: [1] }), isDeepStrictEqual([1], ["1"]));
console.log(
  JSON.stringify(stripVTControlCharacters("\u001b[31mred\u001b[39m")),
  JSON.stringify(styleText("red", "x")),
  JSON.stringify(styleText(["bold", "underline"], "y")),
);
console.log(
  parseArgs({
    args: ["-f", "--bar=b", "pos"],
    options: { f: { type: "boolean", short: "f" }, bar: { type: "string" } },
    allowPositionals: true,
  }),
);
console.log(
  typeof util.TextEncoder,
  util.inspect.custom.toString(),
  typeof util.deprecate,
  typeof util.debuglog("x"),
  util.inspect.defaultOptions.depth,
);
class Custom {
  [util.inspect.custom](depth, options) {
    return `Custom<${depth}>`;
  }
}
console.log(new Custom(), inspect(new Custom()), [new Custom()]);
