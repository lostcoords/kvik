// Comprehensive node:util and node:util/types coverage against Node 26.10.
import * as utilNs from "node:util";
import util, {
  callbackify,
  debug,
  debuglog,
  deprecate,
  format,
  formatWithOptions,
  inherits,
  inspect,
  isDeepStrictEqual,
  parseArgs,
  promisify,
  stripVTControlCharacters,
  styleText,
  toUSVString,
  types,
} from "node:util";
import typesDefault, { isDate, isPromise, isUint8Array } from "node:util/types";
import bareUtil from "util";
import bareTypes from "util/types";

console.log(
  util === bareUtil,
  types === typesDefault,
  types === bareTypes,
  isDate === types.isDate,
  isPromise === types.isPromise,
  isUint8Array === types.isUint8Array,
  debug === debuglog,
);

// promisify & callbackify
const obj = {
  prefix: "hi",
  greet(name, cb) {
    cb(null, `${this.prefix} ${name}`);
  },
};
obj.greetAsync = promisify(obj.greet);
console.log(await obj.greetAsync("kvik"));

const syncThrow = promisify(() => {
  throw new Error("sync-boom");
});
await syncThrow().catch((e) => console.log("syncThrow:", e.message));

const customTarget = () => {};
customTarget[promisify.custom] = async () => "custom-val";
console.log("custom:", await promisify(customTarget)());

try {
  promisify(123);
} catch (e) {
  console.log("promisify bad:", e.name, e.code);
}

const cbFn = callbackify(async function compute(x) {
  if (x === 0) throw null;
  if (x < 0) throw new Error("neg");
  return x + 1;
});
await new Promise((resolve) =>
  cbFn(5, (e, v) => {
    console.log("cb ok:", e, v);
    resolve();
  }),
);
await new Promise((resolve) =>
  cbFn(-1, (e) => {
    console.log("cb err:", e.message);
    resolve();
  }),
);
await new Promise((resolve) =>
  cbFn(0, (e) => {
    console.log("cb falsy:", e.code, e.reason);
    resolve();
  }),
);

// format & formatWithOptions
const circ = {};
circ.self = circ;
console.log(format("%j %d %i %f %% %c%s", circ, -0, "0x10", "3.5x", "ignored", "ok"));
console.log(formatWithOptions({ depth: 0 }, { a: { b: 1 } }));
console.log(JSON.stringify(formatWithOptions({ colors: true }, "%s", { a: 1 })));
try {
  formatWithOptions(null, "a");
} catch (e) {
  console.log("formatWithOptions bad:", e.name, e.code);
}

// inspect colors, showHidden, positional undefined, and custom 3rd arg
console.log(JSON.stringify(inspect(42, { colors: true })));
console.log(JSON.stringify(inspect({ a: undefined, d: new Date(0), b: true, n: null, s: "hi" }, { colors: true })));
console.log(inspect({ a: { b: 1 } }, undefined, 0));
console.log(inspect(Object.defineProperty({ a: 1 }, "hidden", { value: 2 }), { showHidden: true }));
console.log(
  inspect({
    [inspect.custom](_depth, _options, fn) {
      return `same:${fn === inspect}`;
    },
  }),
);

// styleText & stripVTControlCharacters
console.log(JSON.stringify(styleText("red", "hello", { validateStream: false })));
console.log(JSON.stringify(styleText(["bold", "underline"], "hi", { validateStream: false })));
console.log(JSON.stringify(styleText(["red", "blue"], "text", { validateStream: false })));
console.log(JSON.stringify(styleText(["bold", "dim"], "text", { validateStream: false })));
console.log(
  JSON.stringify(styleText("bold", `a${styleText("dim", "b", { validateStream: false })}c`, { validateStream: false })),
);
console.log(JSON.stringify(styleText("none", "plain", { validateStream: false })));
console.log(JSON.stringify(styleText(["grey", "faint", "strikeThrough"], "s", { validateStream: false })));
console.log(
  JSON.stringify(
    stripVTControlCharacters(
      "\x1b[31mred\x1b[39m \x1b]8;;https://a\x07link\x1b]8;;\x07\x1b]0;t\x1b\\\x1b]0;u\x9c\x1b7\x1b8\x1b=\x1b>\x1bc\x1b~!",
    ),
  ),
);
for (const fn of [
  () => styleText("not-a-color", "x", { validateStream: false }),
  () => styleText("red", 123, { validateStream: false }),
  () => styleText("red", "x", { stream: 123 }),
  () => stripVTControlCharacters(123),
]) {
  try {
    fn();
  } catch (e) {
    console.log("style/strip err:", e.name, e.code);
  }
}

// parseArgs
console.log(
  parseArgs({
    args: ["-ab", "-oVal", "-o", "Val2", "--no-color", "--name=kvik", "p1", "--", "--raw"],
    options: {
      a: { type: "boolean", short: "a" },
      b: { type: "boolean", short: "b" },
      out: { type: "string", short: "o", multiple: true },
      color: { type: "boolean", default: true },
      name: { type: "string" },
      def: { type: "string", default: "d" },
    },
    allowNegative: true,
    allowPositionals: true,
    tokens: true,
  }),
);
console.log(
  "parseArgs nonstrict:",
  parseArgs({
    args: ["--flag=1", "--no-unknown", "--no-str", "--no-", "--no-flag=2", "--=foo", "--str"],
    options: { str: { type: "string" }, flag: { type: "boolean" } },
    strict: false,
    allowNegative: true,
  }),
);
console.log("parseArgs dash:", parseArgs({ args: ["--str", "-"], options: { str: { type: "string" } } }));
for (const cfg of [
  { args: ["--unknown"] },
  { args: ["pos"] },
  { args: ["--str"], options: { str: { type: "string" } } },
  { args: ["--str", "-a"], options: { str: { type: "string" } } },
  { args: ["--flag=1"], options: { flag: { type: "boolean" } } },
  { args: ["--=foo"] },
]) {
  try {
    parseArgs(cfg);
  } catch (e) {
    console.log("parseArgs err:", e.name, e.code);
  }
}

// types
function argsObj() {
  // biome-ignore lint/complexity/noArguments: tests util.types.isArgumentsObject.
  return arguments;
}
function* genFn() {
  yield 1;
}
async function* asyncGenFn() {
  yield 1;
}
async function asyncFn() {}
const detachedBuf = new ArrayBuffer(4);
const detachedDv = new DataView(detachedBuf);
detachedBuf.transfer();
console.log("types:", [
  types.isDate(new Date()),
  types.isDate(Object.create(Date.prototype)),
  types.isDate(Object.setPrototypeOf(new Date(), null)),
  types.isRegExp(/a/),
  types.isRegExp(RegExp.prototype),
  types.isMap(new Map()),
  types.isSet(new Set()),
  types.isWeakMap(new WeakMap()),
  types.isWeakSet(new WeakSet()),
  types.isPromise(Promise.resolve()),
  types.isPromise({ then() {} }),
  types.isProxy(new Proxy({}, {})),
  types.isProxy({}),
  types.isNativeError(new TypeError("t")),
  types.isNativeError(Object.create(Error.prototype)),
  types.isArrayBuffer(new ArrayBuffer(2)),
  types.isSharedArrayBuffer(new SharedArrayBuffer(2)),
  types.isAnyArrayBuffer(new SharedArrayBuffer(2)),
  types.isDataView(new DataView(new ArrayBuffer(2))),
  types.isDataView(detachedDv),
  types.isTypedArray(new Uint8Array(1)),
  types.isTypedArray(new DataView(new ArrayBuffer(1))),
  types.isUint8Array(new Uint8Array(1)),
  types.isInt32Array(new Int32Array(1)),
  types.isFloat64Array(new Float64Array(1)),
  types.isBigInt64Array(new BigInt64Array(1)),
  types.isBoxedPrimitive(new Boolean(true)),
  types.isBoxedPrimitive(new Number(1)),
  types.isBoxedPrimitive(new String("a")),
  types.isBoxedPrimitive(Object(Symbol("s"))),
  types.isBoxedPrimitive(Object(1n)),
  types.isBoxedPrimitive("a"),
  types.isArgumentsObject(argsObj()),
  types.isAsyncFunction(asyncFn),
  types.isAsyncFunction(asyncGenFn),
  types.isGeneratorFunction(genFn),
  types.isGeneratorFunction(asyncGenFn),
  types.isGeneratorObject(genFn()),
  types.isGeneratorObject(genFn.prototype),
  types.isGeneratorObject(asyncGenFn()),
  types.isMapIterator(new Map().entries()),
  types.isSetIterator(new Set().values()),
  types.isModuleNamespaceObject(utilNs),
  types.isModuleNamespaceObject({}),
]);

// isDeepStrictEqual
const c1 = { a: 1 };
c1.self = c1;
const c2 = { a: 1 };
c2.self = c2;
const k1 = { x: 1 };
const k2 = { x: 1 };
console.log("deep:", [
  isDeepStrictEqual(NaN, NaN),
  isDeepStrictEqual(0, -0),
  isDeepStrictEqual({ a: undefined }, {}),
  isDeepStrictEqual([, 1], [undefined, 1]),
  isDeepStrictEqual(new Date(NaN), new Date(NaN)),
  isDeepStrictEqual(/a/g, /a/g),
  isDeepStrictEqual(/a/g, /a/i),
  isDeepStrictEqual(new Error("e"), new Error("e")),
  isDeepStrictEqual(new Error("e"), new TypeError("e")),
  isDeepStrictEqual(new AggregateError([new Error("a")], "m"), new AggregateError([new Error("b")], "m")),
  isDeepStrictEqual(new Uint8Array([1, 2]), new Uint8Array([1, 2])),
  isDeepStrictEqual(new Uint8Array([1, 2]), new Int8Array([1, 2])),
  isDeepStrictEqual(new Set([{ a: 1 }, { b: 2 }]), new Set([{ b: 2 }, { a: 1 }])),
  isDeepStrictEqual(new Map([[{ k: 1 }, [2]]]), new Map([[{ k: 1 }, [2]]])),
  isDeepStrictEqual(
    new Map([
      [k1, 1],
      [k2, 2],
    ]),
    new Map([
      [k1, 2],
      [k2, 1],
    ]),
  ),
  isDeepStrictEqual(c1, c2),
  isDeepStrictEqual(Object.create(null), {}),
  isDeepStrictEqual(new Number(NaN), new Number(NaN)),
  isDeepStrictEqual(Object.setPrototypeOf(new Number(1), null), Object.setPrototypeOf(new Number(1), null)),
  isDeepStrictEqual(argsObj(1, 2), { 0: 1, 1: 2 }),
  isDeepStrictEqual(Promise.resolve(1), Promise.resolve(2)),
  isDeepStrictEqual(new WeakMap(), new WeakMap()),
  isDeepStrictEqual(new URL("https://a.com"), new URL("https://b.com")),
  isDeepStrictEqual(Object.defineProperty({}, Symbol.toStringTag, { value: "Foo" }), {}),
]);

// inherits & toUSVString & deprecate & callbackify metadata
function Base() {}
Base.prototype.hi = () => "base";
function Sub() {}
inherits(Sub, Base);
console.log("inherits:", new Sub().hi(), Sub.super_ === Base);
console.log("toUSVString:", toUSVString("a\uD800b").codePointAt(1));
try {
  toUSVString(Symbol("x"));
} catch (e) {
  console.log("toUSVString sym:", e.name);
}
process.removeAllListeners("warning");
const warnings = [];
process.on("warning", (warning) => warnings.push([warning.name, warning.code, warning.message]));
const dep1 = deprecate((x) => x * 2, "old api", "DEP0001");
const dep2 = deprecate((x) => x * 3, "old api 2", "DEP0001");
class OldClass {
  constructor(v) {
    this.v = v;
  }
}
const DepClass = deprecate(OldClass, "old class", "DEP0002");
console.log("deprecate:", dep1(4), dep2(5), new DepClass(9).v);
await new Promise((resolve) => process.nextTick(resolve));
console.log("warnings:", warnings);
console.log("cb meta:", cbFn.name, cbFn.length);
console.log("debuglog:", debuglog("kvik_off").enabled);
