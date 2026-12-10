/**
 * The values of the parity test of `node:buffer`, `node:path`, and `node:url`. `generate.ts` writes what Node gives for
 * each case to `expected.json`, and `tests/compat.rs` compares kvik with it. A case runs a function and gives a
 * value or a thrown error, both as text.
 */
import bufferModule, * as bufferNamespace from "node:buffer";
import EventEmitter, * as events from "node:events";
import { Buffer, constants, isAscii, isUtf8, kMaxLength } from "node:buffer";
import path, { type FormatInputPathObject } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

type Case = [name: string, run: () => unknown];

/** The `inspect` of the runtime under test: `util.inspect` for `generate.ts`, and the `inspect` of kvik for the test. */
export const hooks: { inspect: (value: unknown) => string } = {
  inspect: () => {
    throw new Error("Set hooks.inspect before the cases run.");
  },
};

/**
 * The text of a value in a case: bytes in hex with their class, numbers that JSON cannot write, and an error with its
 * code and message. The maximum length of a buffer differs, so a message names it.
 */
export function plain(value: unknown): unknown {
  if (value === undefined) return "undefined";
  if (typeof value === "bigint") return `${value}n`;
  if (typeof value === "number") {
    if (Object.is(value, -0)) return "-0";
    return Number.isFinite(value) ? value : String(value);
  }
  if (typeof value === "function" || typeof value === "symbol") return String(value);
  if (value instanceof Uint8Array) {
    const hex = Array.from(value, (byte) => byte.toString(16).padStart(2, "0")).join("");
    return `${Buffer.isBuffer(value) ? "Buffer" : "Uint8Array"}:${hex}`;
  }
  if (value instanceof Error) {
    const code = (value as Error & { code?: string }).code;
    return `${value.name}[${code}]: ${value.message.replaceAll(`&& <= ${kMaxLength}.`, "&& <= kMaxLength.")}`;
  }
  if (Array.isArray(value)) return value.map(plain);
  if (value instanceof URL) return `URL:${value.href}`;
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(Object.entries(value).map((entry) => [entry[0], plain(entry[1])]));
  }
  return value;
}

/** What a case gives as JSON text: its value, or `threw` and its error, with the name of the system as `<platform>`. */
export function outcome(run: () => unknown): string {
  let text: string;
  try {
    text = JSON.stringify(plain(run()));
  } catch (error) {
    text = `threw ${JSON.stringify(plain(error))}`;
  }
  return text.replace(/darwin|linux/g, "<platform>");
}

/** The text of an outcome, or for a long one its length and a 53-bit hash, to keep `expected.json` small. */
export function summary(text: string): string {
  if (text.length <= 200) return text;
  let first = 0xdeadbeef;
  let second = 0x41c6ce57;
  for (let index = 0; index < text.length; index++) {
    const code = text.charCodeAt(index);
    first = Math.imul(first ^ code, 2654435761);
    second = Math.imul(second ^ code, 1597334677);
  }
  first = Math.imul(first ^ (first >>> 16), 2246822507) ^ Math.imul(second ^ (second >>> 13), 3266489909);
  second = Math.imul(second ^ (second >>> 16), 2246822507) ^ Math.imul(first ^ (first >>> 13), 3266489909);
  return `${text.length} chars #${(4294967296 * (2097151 & second) + (first >>> 0)).toString(16)}`;
}

/** The cases of a function over a list of inputs. */
function over<T>(name: string, inputs: readonly T[], run: (input: T) => unknown): Case[] {
  return inputs.map((input, index) => [`${name} #${index} ${JSON.stringify(plain(input))}`, () => run(input)]);
}

const cases: Case[] = [];

const texts = ["", "a", "hello", "héllo wörld", "€", "😀", "a😀b", "\ud800", "x\udc00", "a\u0000b", "\ufeffbom", "日本語"];
const encodings = ["utf8", "utf16le", "latin1", "ascii", "base64", "base64url", "hex"];
const aliases = ["utf-8", "UTF8", "Utf-8", "ucs2", "ucs-2", "UCS2", "UTF-16LE", "binary", "BINARY", "Hex", "BASE64"];

cases.push(
  ...over("encoding alias", aliases, (alias) => {
    const text = "héllo €😀";
    const bytes = Buffer.from(text, alias as BufferEncoding);
    const raw = Buffer.from([0xe9, 0x41, 0xff, 0x80]);
    return [bytes, bytes.toString(alias as BufferEncoding), Buffer.byteLength(text, alias as BufferEncoding), raw.toString(alias as BufferEncoding)];
  }),
);

for (const encoding of encodings) {
  cases.push(
    ...over(`from/toString ${encoding}`, texts, (text) => {
      const bytes = Buffer.from(text, encoding as BufferEncoding);
      return [bytes, bytes.toString(encoding as BufferEncoding), Buffer.byteLength(text, encoding as BufferEncoding)];
    }),
  );
}

const base64Texts = [
  "YQ==", "YQ", "Y", "YWJj", "YWJ", "YW Jj", "YW\nJj", "YW$Jj", "Y=Q=", "YQ==YQ==", "YQ=a", "-_-_", "+/+/", "a-b_",
  "====", "=YQ", "YQ=", "YQ===", "YWJjZA==é", "éYQ", "SGVsbG8sIFdvcmxkIQ==", "SGVsbG8sIFdvcmxkIQ", "////", "____",
];
for (const encoding of ["base64", "base64url"]) {
  cases.push(
    ...over(`base64 text ${encoding}`, base64Texts, (text) => [
      Buffer.from(text, encoding as BufferEncoding),
      Buffer.byteLength(text, encoding as BufferEncoding),
    ]),
  );
}

cases.push(
  ...over(
    "hex text",
    ["", "0", "00", "0g", "g0", "abcdefz", "ABCDEF", "0a1B2c", "00 11", "0x11", "zz", "1", "12345", "abcdefgh"],
    (text) => [Buffer.from(text, "hex"), Buffer.byteLength(text, "hex")],
  ),
);

const byteLists: number[][] = [
  [],
  [0x41],
  [0xef, 0xbb, 0xbf, 0x41],
  [0x41, 0xff, 0xc3, 0xe2, 0x82],
  [0xe2, 0x82, 0xac],
  [0xf0, 0x9f, 0x98, 0x80],
  [0xf0, 0x9f, 0x98],
  [0xc0, 0x80],
  [0xed, 0xa0, 0x80],
  [0xf4, 0x90, 0x80, 0x80],
  [0x41, 0x00, 0x42],
  [0x3d, 0xd8, 0x00, 0xde],
  [0x3d, 0xd8],
  [0x41, 0x00, 0x42],
  [0xe9, 0xff, 0x41, 0x80],
  [0xfb, 0xff, 0xfe],
  [0xfb, 0xff],
  [0xfb],
];
for (const encoding of encodings) {
  cases.push(...over(`toString ${encoding}`, byteLists, (list) => Buffer.from(list).toString(encoding as BufferEncoding)));
}

cases.push(
  ...over("toString range", [
    [undefined, undefined], [0, 3], [1, 3], [-1, 3], [2, 1], [0, 100], [100, 200], [Number.NaN, 2], ["1", "3"],
    [1.5, 3.9], [0, 0], [3, undefined], [undefined, 2], [null, 2], [0, null],
  ] as [unknown, unknown][], (range) => Buffer.from("héllo").toString("utf8", range[0] as number, range[1] as number)),
  ...over("toString unknown encoding", ["x", "", null, 5, "utf9"], (encoding) =>
    Buffer.from("a").toString(encoding as BufferEncoding),
  ),
  ["toString default", () => [Buffer.from("héllo").toString(), Buffer.from("héllo").toString(undefined)]],
  ["lone surrogate", () => [Buffer.from("\ud83d"), Buffer.from("\ud83dx"), Buffer.from("a\udc00")]],
);

cases.push(
  ...over(
    "from value",
    [
      [1, 2, 300, -1, 1.5, "7", "x", null],
      { length: 2, 0: 1, 1: 2 },
      { length: "x" },
      { length: -1 },
      { type: "Buffer", data: [1, 2, 3] },
      { type: "Buffer", data: "no" },
      new String("abc"),
      new Uint16Array([1, 257, 65535]),
      new Uint8Array([1, 2, 3]),
      new Float32Array([1.5, 255.9, -1]),
      Buffer.from("xyz"),
      { [Symbol.toPrimitive]: () => "prim" },
      { valueOf: () => "from valueOf" },
      { valueOf: () => [9, 8] },
      new ArrayBuffer(3),
      5,
      undefined,
      null,
      true,
      {},
      Symbol.iterator,
      () => 1,
    ] as unknown[],
    (value) => Buffer.from(value as string),
  ),
  ...over(
    "from arrayBuffer",
    [[], [1], [1, 2], [0, 2], [3], [4], [0, 4], [1, -1], [1, 0], ["1", "2"], [Number.NaN, 1], [1.5, 1], [0, 1.9]] as unknown[][],
    (args) => {
      const memory = new Uint8Array([10, 20, 30]).buffer;
      const bytes = (Buffer.from as (...values: unknown[]) => Buffer)(memory, ...args);
      bytes[0] = 99;
      return [bytes, new Uint8Array(memory), bytes.byteOffset, bytes.buffer === memory];
    },
  ),
  ["from copies", () => {
    const source = Buffer.from([1, 2, 3]);
    const copy = Buffer.from(source);
    source[0] = 9;
    return [copy, source];
  }],
  ["from view of a larger buffer", () => {
    const source = Buffer.from([1, 2, 3, 4]).subarray(1, 3);
    const copy = Buffer.from(source);
    return [copy, copy.length, copy.byteOffset >= 0];
  }],
  ["of", () => [Buffer.of(1, 2, 300, -1), Buffer.of(), Buffer.isBuffer(Buffer.of(1))]],
);

cases.push(
  ...over(
    "alloc",
    [
      [0], [3], [3, 1], [3, 0], [5, "ab"], [5, "é"], [5, "€"], [4, "abcd", "hex"], [4, "ab", "hex"], [4, "zz", "hex"],
      [3, ""], [3, Buffer.from([1, 2])], [3, new Uint8Array([7])], [3, Buffer.alloc(0)], [3, 257], [3, -1], [3, 1.9],
      [3, true], [3, null], [3, {}], [4, "aGk=", "base64"], [4, "hi", "utf16le"], [4, "x", "latin1"], [3, "a", "nope"],
      [-1], [1.5], ["3"], [undefined], [Number.NaN], [2 ** 53],
    ] as unknown[][],
    (args) => (Buffer.alloc as (...values: unknown[]) => Buffer)(...args),
  ),
  ["allocUnsafe", () => [Buffer.allocUnsafe(3).length, Buffer.allocUnsafeSlow(4).length, Buffer.allocUnsafe(0).length]],
  ["allocUnsafe errors", () => {
    const results: unknown[] = [];
    for (const size of [-1, "3", undefined, null]) {
      try {
        Buffer.allocUnsafe(size as number);
      } catch (error) {
        results.push(plain(error));
      }
    }
    return results;
  }],
);

cases.push(
  ["concat", () => [
    Buffer.concat([]),
    Buffer.concat([Buffer.from("ab"), Buffer.from("cd")]),
    Buffer.concat([Buffer.from("ab"), new Uint8Array([1, 2])]),
    Buffer.concat([Buffer.from("ab"), Buffer.from("cd")], 3),
    Buffer.concat([Buffer.from("ab"), Buffer.from("cd")], 6),
    Buffer.concat([Buffer.from("ab"), Buffer.from("cd")], 0),
    Buffer.concat([Buffer.from("ab")], 1),
  ]],
  ...over("concat error", [5, [1], ["a"], [Buffer.from("a"), null], undefined, null, "ab", {}], (list) =>
    Buffer.concat(list as Buffer[]),
  ),
  ...over(
    "concat edge",
    [
      [[], -1], [[], 5], [[], "x"], [[], undefined], [[Buffer.from("a")], -1], [[1], -1], [[1], 2], [[Buffer.from("ab"), 1], 2],
      [[Buffer.from("ab"), 1], undefined], [[Buffer.from("ab")], 0], [[Buffer.from("ab")], 5]
    ] as unknown[][],
    (args) => Buffer.concat(args[0] as Buffer[], args[1] as number),
  ),
  ...over("concat length error", [-1, 1.5, "2", null, Number.NaN, 2 ** 53], (length) =>
    Buffer.concat([Buffer.from("ab")], length as number),
  ),
);

cases.push(
  ...over("isBuffer", [Buffer.alloc(1), new Uint8Array(1), "a", null, undefined, {}, Buffer.from("a").subarray(0)], (value) =>
    Buffer.isBuffer(value),
  ),
  ...over(
    "isEncoding",
    [...encodings, ...aliases, "utf-16le", "", "x", "utf9", "UCS-2", null, undefined, 5, "base64 ", "latin-1"],
    (value) => Buffer.isEncoding(value as string),
  ),
  ...over(
    "byteLength",
    [
      ["héllo"], ["héllo", "utf8"], ["héllo", "ascii"], ["héllo", "latin1"], ["héllo", "ucs2"], ["héllo", "hex"],
      ["aGVsbG8=", "base64"], ["aGVsbG8", "base64"], ["aGVsbG8==", "base64url"], ["", "base64"], ["=", "base64"],
      ["==", "base64"], ["a", "base64"], ["😀"], ["\ud800"], ["a\udc00b"], ["x", "nope"], ["x", null], ["x", ""],
      [new Uint8Array(5)], [new ArrayBuffer(7)], [new Uint16Array(3)], [new DataView(new ArrayBuffer(4))], [5], [null],
      [undefined], [{}],
    ] as unknown[][],
    (args) => (Buffer.byteLength as (...values: unknown[]) => number)(...args),
  ),
  ...over(
    "compare static",
    [
      ["a", "a"], ["a", "b"], ["b", "a"], ["ab", "a"], ["a", "ab"], ["", ""], ["", "a"], ["\u00ff", "\u0001"],
    ] as [string, string][],
    (pair) => [Buffer.compare(Buffer.from(pair[0], "latin1"), Buffer.from(pair[1], "latin1"))],
  ),
  ...over("compare static error", [[1, Buffer.alloc(1)], [Buffer.alloc(1), "a"], [[], []]] as unknown[][], (pair) =>
    Buffer.compare(pair[0] as Buffer, pair[1] as Buffer),
  ),
);

const sample = Buffer.from("abcdefghij");
cases.push(
  ...over(
    "compare method",
    [
      ["abcdefghij"], ["abcdefghik"], ["abc"], ["b"], [""],
      ["cde", 0, 3, 2, 5], ["cde", 0, 3, 2, 6], ["cde", 1, 3, 2, 5], ["cde", 0, 3, 5, 2], ["cde", 3, 3, 2, 5],
      ["cde", 0, 3, 2, 2], ["cde", 0, 0, 0, 0], ["cde", 5], ["cde", 0, 9], ["cde", -1], ["cde", 0, 1.5], ["cde", "1"],
      ["cde", 0, 3, 0, 99], [5], [null],
    ] as unknown[][],
    (args) => {
      const target = typeof args[0] === "string" ? Buffer.from(args[0]) : args[0];
      return (sample.compare as (...values: unknown[]) => number)(target, ...args.slice(1));
    },
  ),
  ...over("equals", [["abcdefghij"], ["abcdefghik"], ["abc"], [""]], (args) => sample.equals(Buffer.from(args[0] as string))),
  ["equals other", () => [sample.equals(new Uint8Array(sample)), sample.equals(sample), Buffer.alloc(0).equals(Buffer.alloc(0))]],
  ...over("equals error", [5, "a", null, undefined, [1]], (value) => sample.equals(value as Buffer)),
);

cases.push(
  ...over(
    "copy",
    [
      [], [0], [2], [0, 0], [0, 3], [0, 3, 6], [0, 3, 6, 4], [3, 1, 4], [0, 8], [8, 0, 10], [9, 0], [10], [11], [-1],
      [0, -1], [0, 11], [0, 0, -1], [0, 0, 0], [1.9, 1.9, 4.9], ["1", "2", "5"], [Number.NaN, Number.NaN, Number.NaN],
      [0, 0, 100], [0, 10], [0, 10, 12],
    ] as unknown[][],
    (args) => {
      const target = Buffer.alloc(10, "-");
      const count = (sample.copy as (...values: unknown[]) => number)(target, ...args);
      return [count, target];
    },
  ),
  ["copy overlapping", () => {
    const bytes = Buffer.from("abcdef");
    const first = bytes.copy(bytes, 2, 0, 4);
    const second = Buffer.from("abcdef");
    const count = second.copy(second, 0, 2, 6);
    return [first, bytes, count, second];
  }],
  ["copy to other views", () => {
    const target = new Uint16Array(2);
    const count = Buffer.from([1, 2, 3, 4]).copy(target as unknown as Uint8Array);
    return [count, Array.from(target)];
  }],
  ...over("copy error", [5, "a", null, undefined, {}, [1]], (value) => sample.copy(value as Buffer)),
);

cases.push(
  ["slice and subarray share memory", () => {
    const bytes = Buffer.from("abcdef");
    const slice = bytes.slice(1, 4);
    const sub = bytes.subarray(2);
    slice[0] = 0x58;
    sub.fill(0x59, 1, 2);
    return [bytes, slice, sub, Buffer.isBuffer(slice), Buffer.isBuffer(sub), slice.buffer === bytes.buffer, slice.byteOffset - bytes.byteOffset];
  }],
  ...over(
    "slice range",
    [
      [], [1], [-2], [1, 3], [-3, -1], [3, 1], [0, 100], [100], [-100, 2], [1.9, 3.9], ["1", "3"], [Number.NaN, 2],
      [undefined, 2], [null, 2], [2, null], [Number.POSITIVE_INFINITY], [Number.NEGATIVE_INFINITY, 2], [0, -0],
    ] as unknown[][],
    (args) => {
      const bytes = Buffer.from("abcdef");
      const slice = (bytes.slice as (...values: unknown[]) => Buffer)(...args);
      const sub = (bytes.subarray as (...values: unknown[]) => Buffer)(...args);
      return [slice, sub, slice.length];
    },
  ),
  ["species", () => {
    const bytes = Buffer.from([1, 2, 3]);
    const mapped = bytes.map((byte) => byte * 2);
    const filtered = bytes.filter((byte) => byte > 1);
    return [Buffer.isBuffer(mapped), mapped, Buffer.isBuffer(filtered), filtered, Buffer.isBuffer(bytes.toReversed()), bytes instanceof Uint8Array, bytes.constructor === Buffer];
  }],
  ["statics", () => [Buffer.name, Buffer.length, typeof Buffer.prototype.readUInt8, Buffer.prototype.readUint8 === Buffer.prototype.readUInt8, Object.getPrototypeOf(Buffer) === Uint8Array, typeof Buffer.poolSize]],
  ["new Buffer", () => [
    (Buffer as unknown as (value: unknown) => Buffer)(2),
    new (Buffer as unknown as new (value: unknown, encoding?: string) => Buffer)("abc", "hex"),
    new (Buffer as unknown as new (value: unknown) => Buffer)([1, 2]),
    new (Buffer as unknown as new (value: unknown) => Buffer)(3),
  ]],
  ["new Buffer errors", () => {
    try {
      new (Buffer as unknown as new (value: unknown, encoding?: string) => Buffer)(3, "utf8");
    } catch (error) {
      return plain(error);
    }
    return "no error";
  }],
  ["toJSON", () => [
    Buffer.from("ab").toJSON(),
    JSON.stringify(Buffer.from("ab")),
    JSON.stringify({ a: Buffer.alloc(0) }),
    Buffer.from(JSON.parse(JSON.stringify(Buffer.from("héllo")))),
  ]],
);

const writeCalls: unknown[][] = [
  ["ab"], ["abcdefghij"], ["ab", 2], ["ab", 4], ["ab", 5], ["ab", 6], ["ab", 0, 1], ["abcd", 1, 2], ["ab", 1, 99], ["é€😀", 0],
  ["é€😀", 1], ["é€😀", 0, 1], ["é€😀", 0, 2], ["é€😀", 0, 3], ["é€😀", 0, 5], ["é€😀", 0, 6], ["é€😀", 0, 8], ["é€😀", 0, 9],
  ["é€😀", 0, 10], ["é€😀", 0, "latin1"], ["abc", "hex"], ["616263", "hex"], ["6162636", "hex"], ["61zz", "hex"],
  ["616263", 1, "hex"], ["616263", 4, "hex"], ["616263", 1, 2, "hex"], ["YWJj", "base64"], ["YWJj", 1, "base64"],
  ["YWJj", 4, 1, "base64"], ["YWJj", 9, 1, "base64"], ["ab", "utf16le"], ["abc", "ucs2"], ["abc", 1, "ucs2"],
  ["abc", 0, 3, "ucs2"], ["abc", 0, 4, "ucs2"], ["abc", 0, 1, "ucs2"], ["😀", 0, 3, "ucs2"], ["éé", "latin1"],
  ["éé", "ascii"], ["é€", 0, 2, "latin1"], ["a", "nope"], ["a", 0, "nope"], ["a", 0, 1, "nope"], ["", 0], ["", 10],
  ["ab", -1], ["ab", 11], ["ab", 1.5], ["ab", "1"], ["ab", 0, -1], ["ab", 0, 11], ["ab", 0, 1.5], ["ab", null], [5], [null],
  [undefined], [{}], ["ab", undefined, undefined, "hex"], ["ab", undefined, 1],
];
cases.push(
  ...over("write", writeCalls, (args) => {
    const target = Buffer.alloc(10, "-");
    const count = (target.write as (...values: unknown[]) => number)(...args);
    return [count, target];
  }),
);

const fillCalls: unknown[][] = [
  [0], [1], [255], [256], [-1], [1.9], [97], ["a"], ["ab"], ["abc"], [""], ["é"], ["€"], ["😀"], ["a", 2], ["a", 2, 5],
  ["ab", 1, 6], ["ab", 5, 5], ["ab", 6, 5], ["ab", "latin1"], ["é", "latin1"], ["é", 1, 4, "latin1"], ["61", "hex"],
  ["6162", "hex"], ["616", "hex"], ["zz", "hex"], ["YQ==", "base64"], ["a", "utf16le"], ["ab", "ucs2"], ["a", "nope"],
  ["a", 0, 3, "nope"], [Buffer.from("xy")], [Buffer.from("xy"), 3], [Buffer.from("xyz"), 1, 8], [Buffer.alloc(0)],
  [new Uint8Array([5, 6])], [new Uint16Array([5, 6])], [true], [null], [undefined], [{}], [[1]], ["1"], [Number.NaN],
  [1, 11], [1, 0, 11], [1, -1], [1, 0, -1], [1, 1.5], [1, 0, 1.5], [1, "a"], [1, 2, 4], [1, 9], [1, 10], [1, 11, 12],
  [5, 3, 1], [1, 2, undefined], [1, undefined, 3], ["a", undefined, 3], ["a", undefined, undefined, "hex"],
];
cases.push(
  ...over("fill", fillCalls, (args) => {
    const target = Buffer.alloc(10, "-");
    const result = (target.fill as (...values: unknown[]) => Buffer)(...args);
    return [result === target, target];
  }),
);

const haystacks = ["abcabc", "a😀b😀", "", "aaaa"];
const needles: unknown[] = ["a", "c", "bc", "", "z", "abcabc", "abcabcd", 97, 99, 0, 256 + 97, -1, 99.9, Buffer.from("bc"), Buffer.alloc(0), new Uint8Array([97]), "😀"];
const offsets: unknown[][] = [
  [], [0], [1], [2], [3], [5], [6], [7], [99], [-1], [-3], [-6], [-7], [-99], [1.9], [Number.NaN], ["x"], [null], [{}],
  [2 ** 33], [-(2 ** 33)], [0, 3], [0, 2], [3, 6], [3, 99], [0, -1], [0, 0], [5, 3], [undefined, 3],
];
for (const haystack of haystacks) {
  for (const needle of needles) {
    const label = `${JSON.stringify(haystack)} ${JSON.stringify(plain(needle))}`;
    cases.push([`indexOf ${label}`, () => {
      const bytes = Buffer.from(haystack);
      return offsets.map((args) => [
        (bytes.indexOf as (...values: unknown[]) => number)(needle, ...args),
        (bytes.lastIndexOf as (...values: unknown[]) => number)(needle, ...args),
        (bytes.includes as (...values: unknown[]) => boolean)(needle, ...args),
      ]);
    }]);
  }
}
cases.push(
  ["indexOf encodings", () => {
    const bytes = Buffer.from("a😀b😀c", "utf16le");
    const text = Buffer.from("héllo wörld");
    return [
      bytes.indexOf("b", "utf16le"), bytes.indexOf("b", 0, "ucs2"), bytes.indexOf("b", 1, "ucs2"), bytes.indexOf("b", 2, "ucs2"),
      bytes.lastIndexOf("😀", "ucs2"), bytes.lastIndexOf("😀", 5, "ucs2"), bytes.lastIndexOf("😀", 4, "ucs2"),
      bytes.indexOf(Buffer.from([0x62]), 0, "ucs2"), bytes.indexOf(Buffer.from([0x62, 0]), 0, "ucs2"),
      bytes.indexOf(Buffer.from([0x3d, 0xd8]), 1, "ucs2"), bytes.indexOf(Buffer.from([0x3d, 0xd8]), 0, "ucs2"),
      text.indexOf("c3b6", "hex"), text.indexOf("zz", "hex"), text.indexOf("w", "latin1"), text.indexOf("w\u00f6", "latin1"),
      text.indexOf("w", "ascii"), text.indexOf("IHc=", "base64"), text.indexOf("ö", "utf8"), text.indexOf("ö", 3, "utf8"),
      text.indexOf("l", 0, 4, "utf8"), text.lastIndexOf("l", 100, 6, "utf8"), text.includes("wö", 0, "utf8"), text.includes("x", "ascii"),
    ];
  }],
  ...over("indexOf error", [{}, undefined, null, [97], true], (value) => Buffer.from("abc").indexOf(value as string)),
  ["indexOf encoding error", () => {
    const results: unknown[] = [];
    for (const call of [() => Buffer.from("abc").indexOf("a", "nope"), () => Buffer.from("abc").indexOf("a", 0, "nope"), () => Buffer.from("abc").lastIndexOf("a", 0, "nope"), () => Buffer.from("abc").includes("a", "")]) {
      try {
        results.push(call());
      } catch (error) {
        results.push(plain(error));
      }
    }
    return results;
  }],
);

const reads = [
  "readUInt8", "readUInt16LE", "readUInt16BE", "readUInt32LE", "readUInt32BE", "readInt8", "readInt16LE", "readInt16BE",
  "readInt32LE", "readInt32BE", "readBigUInt64LE", "readBigUInt64BE", "readBigInt64LE", "readBigInt64BE", "readFloatLE",
  "readFloatBE", "readDoubleLE", "readDoubleBE", "readUint8", "readUint16LE", "readUint32BE", "readBigUint64LE",
] as const;
const readSource = Buffer.from([0x01, 0x80, 0xff, 0x7f, 0x00, 0xfe, 0x12, 0xf0, 0xaa, 0x55]);
const readOffsets: unknown[] = [undefined, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -1, 1.5, "1", null, Number.NaN, 2 ** 40, Number.POSITIVE_INFINITY];
for (const name of reads) {
  cases.push([`${name}`, () => readOffsets.map((offset) => {
    try {
      return plain((readSource as unknown as Record<string, (offset?: unknown) => unknown>)[name]?.(offset));
    } catch (error) {
      return plain(error);
    }
  })]);
}
cases.push(
  ["readUInt8 on empty", () => {
    const results: unknown[] = [];
    for (const name of ["readUInt8", "readUInt16LE", "readBigInt64BE", "readDoubleLE"]) {
      try {
        results.push((Buffer.alloc(0) as unknown as Record<string, () => unknown>)[name]?.());
      } catch (error) {
        results.push(plain(error));
      }
    }
    return results;
  }],
  ...[true, false].flatMap((signed) =>
    [true, false].flatMap((little) =>
      [1, 2, 3, 4, 5, 6, 0, 7, 1.5, "2", undefined].map((byteLength): Case => [
        `read variable signed=${signed} little=${little} byteLength=${String(byteLength)}`,
        () => {
          const name = `read${signed ? "Int" : "UInt"}${little ? "LE" : "BE"}`;
          return [0, 1, 4, 5, 9, undefined].map((offset) => {
            try {
              return plain((readSource as unknown as Record<string, (...values: unknown[]) => unknown>)[name]?.(offset, byteLength));
            } catch (error) {
              return plain(error);
            }
          });
        },
      ]),
    ),
  ),
);

const numberValues: unknown[] = [
  0, 1, 127, 128, 255, 256, 32767, 32768, 65535, 65536, 2 ** 31 - 1, 2 ** 31, 2 ** 32 - 1, 2 ** 32, 2 ** 40, 2 ** 47 - 1,
  2 ** 47, 2 ** 48 - 1, 2 ** 48, -1, -128, -129, -32768, -32769, -(2 ** 31), -(2 ** 31) - 1, -(2 ** 47), -(2 ** 47) - 1,
  1.5, -1.5, Number.NaN, "5", null, undefined, 1e300, Number.POSITIVE_INFINITY, true,
];
const variableValues: unknown[] = [0, 1, 255, 256, 2 ** 31, 2 ** 32, 2 ** 47, 2 ** 48, -1, -(2 ** 31), -(2 ** 47) - 1, 1.5, Number.NaN, "5"];
const writes = [
  "writeUInt8", "writeUInt16LE", "writeUInt16BE", "writeUInt32LE", "writeUInt32BE", "writeInt8", "writeInt16LE", "writeInt16BE",
  "writeInt32LE", "writeInt32BE", "writeUint8", "writeUint32LE",
] as const;
for (const name of writes) {
  cases.push([`${name}`, () => numberValues.flatMap((value) => [0, 9, 1.5, undefined].map((offset) => {
    const target = Buffer.alloc(10, 0xaa);
    try {
      const result = (target as unknown as Record<string, (...values: unknown[]) => unknown>)[name]?.(value, offset);
      return plain([result, target]);
    } catch (error) {
      return plain(error);
    }
  }))]);
}
for (const signed of [true, false]) {
  for (const little of [true, false]) {
    cases.push([`write variable signed=${signed} little=${little}`, () => {
      const name = `write${signed ? "Int" : "UInt"}${little ? "LE" : "BE"}`;
      return [1, 3, 5, 6, 0, 7].flatMap((byteLength) =>
        variableValues.map((value) => {
          const target = Buffer.alloc(8, 0xaa);
          try {
            const result = (target as unknown as Record<string, (...values: unknown[]) => unknown>)[name]?.(value, 1, byteLength);
            return plain([result, target]);
          } catch (error) {
            return plain(error);
          }
        }),
      );
    }]);
  }
}
const bigValues: unknown[] = [
  0n, 1n, 255n, 2n ** 32n, 2n ** 63n - 1n, 2n ** 63n, 2n ** 64n - 1n, 2n ** 64n, -1n, -(2n ** 63n), -(2n ** 63n) - 1n, 12345678901234567890n,
];
for (const name of ["writeBigUInt64LE", "writeBigUInt64BE", "writeBigInt64LE", "writeBigInt64BE", "writeBigUint64BE"]) {
  cases.push([`${name}`, () => bigValues.flatMap((value) => [0, 2, 3].map((offset) => {
    const target = Buffer.alloc(10, 0xaa);
    try {
      const result = (target as unknown as Record<string, (...values: unknown[]) => unknown>)[name]?.(value, offset);
      return plain([result, target]);
    } catch (error) {
      return plain(error);
    }
  }))]);
}
const floatValues = [0, -0, 1, 1.5, -2.5, 3.14159, Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY, 1e-45, 1e39, 2 ** 24 + 1, 1e300, 5e-324, "2.5", null];
for (const name of ["writeFloatLE", "writeFloatBE", "writeDoubleLE", "writeDoubleBE"]) {
  cases.push([`${name}`, () => floatValues.flatMap((value) => [0, 1, 3, 7].map((offset) => {
    const target = Buffer.alloc(10, 0xaa);
    try {
      const result = (target as unknown as Record<string, (...values: unknown[]) => unknown>)[name]?.(value, offset);
      const back = (target as unknown as Record<string, (...values: unknown[]) => unknown>)[name.replace("write", "read")]?.(offset);
      return plain([result, target, back]);
    } catch (error) {
      return plain(error);
    }
  }))]);
}
cases.push(
  ["swap", () => {
    const results: unknown[] = [];
    for (const [name, size] of [["swap16", 2], ["swap32", 4], ["swap64", 8]] as const) {
      for (const length of [0, size, size * 2, size + 1, size * 5]) {
        const bytes = Buffer.from(Array.from({ length }, (_, index) => index));
        try {
          const same = (bytes[name] as () => Buffer)() === bytes;
          results.push([same, bytes]);
        } catch (error) {
          results.push(plain(error));
        }
      }
    }
    return results;
  }],
  ...over("isUtf8", byteLists, (list) => isUtf8(Buffer.from(list))),
  ...over("isAscii", byteLists, (list) => isAscii(Buffer.from(list))),
  ["isUtf8 inputs", () => [isUtf8(new Uint8Array([0xe2, 0x82, 0xac]).buffer), isAscii(new Uint8Array([1, 2]).buffer), isUtf8(new Uint16Array([0xffff])), isUtf8(Buffer.alloc(0))]],
  ["isUtf8 error", () => {
    try {
      isUtf8("a" as unknown as Buffer);
    } catch (error) {
      return plain(error);
    }
    return "no error";
  }],
  ["constants", () => [constants.MAX_LENGTH === kMaxLength, Object.keys(constants), Object.isFrozen(constants) || "not frozen", kMaxLength > 2 ** 30]],
);

const sliceCalls: unknown[][] = [
  [], [0], [1], [1, 4], [4, 1], [0, 100], [-1], [0, -1], [1.5, 3.5], ["1", "3"], [Number.NaN, 3], [undefined, 3], [100], [13],
  [13, 14], [14, 14], [100, 5], [100, 200], [Number.POSITIVE_INFINITY], [0, Number.POSITIVE_INFINITY], [Number.NEGATIVE_INFINITY, 3],
];
const methodTexts: Record<string, string> = {
  utf8: "é€😀", ucs2: "é€😀", latin1: "éa€", ascii: "éab", hex: "6162636g", base64: "YWJjZA==", base64url: "YWJj-_8",
};
const writeCalls2: unknown[][] = [
  [], [0], [3], [7], [8], [9], [20], [-1], [1.5], ["1"], [0, 0], [0, 1], [0, 3], [0, 4], [0, 99], [5, 99], [7, 3], [0, -1],
  [undefined, 2], [null, null], [3, undefined],
];
for (const prefix of Object.keys(methodTexts)) {
  cases.push(
    [`${prefix}Slice`, () => sliceCalls.map((args) => {
      try {
        return plain((Buffer.from("héllo wörld") as unknown as Record<string, (...values: unknown[]) => unknown>)[`${prefix}Slice`]?.(...args));
      } catch (error) {
        return plain(error);
      }
    })],
    [`${prefix}Write`, () => writeCalls2.map((args) => {
      const target = Buffer.alloc(8, "-");
      try {
        const count = (target as unknown as Record<string, (...values: unknown[]) => unknown>)[`${prefix}Write`]?.(methodTexts[prefix], ...args);
        return plain([count, target]);
      } catch (error) {
        return plain(error);
      }
    })],
    [`${prefix}Write error`, () => [undefined, null, 5, {}].map((value) => {
      try {
        return plain((Buffer.alloc(4) as unknown as Record<string, (...values: unknown[]) => unknown>)[`${prefix}Write`]?.(value));
      } catch (error) {
        return plain(error);
      }
    })],
  );
}

const inspectMax = bufferModule.INSPECT_MAX_BYTES;
cases.push(
  ["parent and offset", () => {
    const bytes = Buffer.from("abcdef");
    const slice = bytes.subarray(2);
    const descriptor = Object.getOwnPropertyDescriptor(Buffer.prototype, "parent");
    return [
      bytes.parent === bytes.buffer, bytes.offset === bytes.byteOffset, slice.parent === bytes.buffer, slice.offset - bytes.offset,
      Buffer.prototype.parent, Buffer.prototype.offset, descriptor?.enumerable, descriptor?.configurable, descriptor?.set,
    ];
  }],
  ["inspect of a buffer", () => [
    Buffer.from("héllo"), Buffer.alloc(0), Buffer.from("a"), Buffer.alloc(50, 1), Buffer.alloc(51, 1), Buffer.alloc(60, 2),
    Buffer.from("abcdef").subarray(1, 3), [Buffer.from("a"), Buffer.from("bc")], { b: Buffer.from("héllo") }, { a: { b: [Buffer.from("xyz")] } },
    new Map([[1, Buffer.from("v")]]),
  ].map((value) => hooks.inspect(value))],
  ["inspect of a buffer method", () => {
    const bytes = Buffer.from("héllo");
    const custom = (bytes as unknown as Record<symbol, () => string>)[Symbol.for("nodejs.util.inspect.custom")];
    return [bytes.inspect(), custom?.call(bytes), Buffer.prototype.inspect === custom, bytes.inspect.length];
  }],
  ["INSPECT_MAX_BYTES", () => {
    const results: unknown[] = [inspectMax, bufferNamespace.INSPECT_MAX_BYTES, bufferModule.INSPECT_MAX_BYTES];
    try {
      for (const limit of [0, 1, 3, 4]) {
        bufferModule.INSPECT_MAX_BYTES = limit;
        results.push(hooks.inspect(Buffer.from("abcd")), Buffer.from("abcd").inspect());
      }
      for (const bad of [-1, "3", Number.NaN, null]) {
        try {
          bufferModule.INSPECT_MAX_BYTES = bad as number;
        } catch (error) {
          results.push(plain(error));
        }
      }
    } finally {
      bufferModule.INSPECT_MAX_BYTES = inspectMax;
    }
    return results;
  }],
);

/** The names that kvik has no module for: they are left out of the comparison of the exports. */
const notImplemented = new Set(["Blob", "File", "resolveObjectURL", "transcode"]);

cases.push(
  ["surface of Buffer", () => Object.getOwnPropertyNames(Buffer).sort()],
  ["surface of Buffer.prototype", () => Object.getOwnPropertyNames(Buffer.prototype).sort().map((name) => {
    const descriptor = Object.getOwnPropertyDescriptor(Buffer.prototype, name);
    const shape = typeof descriptor?.value === "function" ? descriptor.value.length : typeof descriptor?.get;
    return [name, shape, descriptor?.enumerable, descriptor?.configurable, descriptor?.writable];
  })],
  ["surface of the module", () => [
    Object.keys(bufferNamespace).filter((name) => !notImplemented.has(name)).sort(),
    Object.keys(bufferModule).filter((name) => !notImplemented.has(name)).sort(),
    Object.getOwnPropertyDescriptor(bufferModule, "INSPECT_MAX_BYTES")?.enumerable,
  ]],
);

/** A generator of the same numbers in each runtime: the linear congruential generator of Numerical Recipes. */
function random(seed: number): (limit: number) => number {
  let state = seed;
  return (limit) => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return Math.floor((state / 4294967296) * limit);
  };
}

/** A text of `length` characters from `alphabet`, which a code point makes of one or two units. */
function randomText(next: (limit: number) => number, alphabet: readonly string[], length: number): string {
  let text = "";
  for (let index = 0; index < length; index++) text += alphabet[next(alphabet.length)];
  return text;
}

cases.push(
  ["random base64 text", () => {
    const next = random(1);
    const alphabet = [..."AZaz09+/-_= \n$"].concat(["é", "€", "\u0141", "😀", "A", "Q", "=", "b"]);
    return Array.from({ length: 300 }, () => {
      const text = randomText(next, alphabet, next(14));
      return [Buffer.from(text, "base64").toString("hex"), Buffer.from(text, "base64url").toString("hex"), Buffer.byteLength(text, "base64")];
    });
  }],
  ["random hex text", () => {
    const next = random(2);
    const alphabet = [..."0123456789abcdefABCDEFgz x"].concat(["\u0131", "é", "😀", "1", "a"]);
    return Array.from({ length: 300 }, () => {
      const text = randomText(next, alphabet, next(11));
      return [Buffer.from(text, "hex").toString("hex"), Buffer.byteLength(text, "hex")];
    });
  }],
  ["random bytes to text", () => {
    const next = random(3);
    return Array.from({ length: 400 }, () => {
      const bytes = Buffer.from(Array.from({ length: next(10) }, () => (next(3) === 0 ? next(128) : 0x80 + next(128))));
      return [bytes.toString(), bytes.toString("utf16le"), bytes.toString("latin1"), bytes.toString("ascii"), bytes.toString("base64"), bytes.toString("base64url"), bytes.toString("hex")];
    });
  }],
  ["random text round trips", () => {
    const next = random(4);
    const alphabet = ["a", "é", "€", "😀", "\u0000", "\ud800", "\udc00", "z", " ", "\u00ff", "\u0100"];
    return Array.from({ length: 300 }, () => {
      const text = randomText(next, alphabet, next(8));
      return ["utf8", "utf16le", "latin1", "ascii", "base64", "hex"].map((encoding) => {
        const bytes = Buffer.from(text, encoding as BufferEncoding);
        return [bytes.toString("hex"), bytes.toString(encoding as BufferEncoding)];
      });
    });
  }],
  ["random search", () => {
    const next = random(5);
    return Array.from({ length: 600 }, () => {
      const haystack = Buffer.from(randomText(next, ["a", "b", "c"], next(10)));
      const needle = randomText(next, ["a", "b", "c"], next(4));
      const offset = next(5) === 0 ? undefined : next(16) - 8;
      const call = (name: "indexOf" | "lastIndexOf" | "includes"): unknown => (haystack[name] as (...values: unknown[]) => unknown)(needle, offset);
      return [call("indexOf"), call("lastIndexOf"), call("includes"), (haystack.indexOf as (...values: unknown[]) => unknown)(Buffer.from(needle), offset), (haystack.lastIndexOf as (...values: unknown[]) => unknown)(needle.length === 0 ? 98 : needle.charCodeAt(0), offset)];
    });
  }],
  ["random utf16 search", () => {
    const next = random(6);
    return Array.from({ length: 400 }, () => {
      const haystack = Buffer.from(randomText(next, ["a", "b", "😀"], next(8)), "utf16le");
      const needle = randomText(next, ["a", "b", "😀"], next(3));
      const offset = next(4) === 0 ? undefined : next(20) - 10;
      return [(haystack.indexOf as (...values: unknown[]) => unknown)(needle, offset, "utf16le"), (haystack.lastIndexOf as (...values: unknown[]) => unknown)(needle, offset, "utf16le")];
    });
  }],
  ["random write", () => {
    const next = random(7);
    const alphabet = ["a", "é", "€", "😀", "z"];
    return Array.from({ length: 400 }, () => {
      const target = Buffer.alloc(8, "-");
      const text = randomText(next, alphabet, next(6));
      const encoding = ["utf8", "utf16le", "latin1", "ascii", "hex", "base64"][next(6)] as BufferEncoding;
      const count = target.write(encoding === "hex" ? "0a1b2c3d4e" : text, next(9), next(9), encoding);
      return [count, target];
    });
  }],
  ["random slices and copies", () => {
    const next = random(8);
    return Array.from({ length: 400 }, () => {
      const source = Buffer.from("abcdefgh");
      const target = Buffer.alloc(6, "-");
      const [start, end] = [next(20) - 10, next(20) - 10];
      const copied = source.copy(target, next(8), next(9), next(10));
      return [source.slice(start, end), source.subarray(start), copied, target, source.compare(target, next(4), next(7), next(4), next(9))];
    });
  }],
);

const joinInputs: string[][] = [
  [], [""], ["", ""], ["a"], ["a", "b"], ["/a", "b"], ["a", "/b"], ["a/", "/b"], ["a", "", "b"], ["a", "..", "b"],
  ["a", "../..", "b"], ["..", "a"], ["/", ".."], ["/", "/"], ["/a/b", "../../.."], [".", "."], ["./a"], ["a/./b"],
  ["a//b"], ["a/b/"], ["a/b/", "."], ["a/b/", ".."], ["a", "b", ""], ["//a"], ["///a//b"], ["/a/", ""], ["a\\b", "c"],
  ["..", ".."], ["a/..", ".."], ["/a/../.."], [".."], ["../"], ["a/../"], ["a/.."], ["x".repeat(3), "y/z/", "../w"],
  ["foo", "bar", "baz/asdf", "quux", ".."], ["/foo", "../../../bar"], ["foo/", "../.."], ["…", "é/ö"], ["...", "a"], [".a", "..b"],
];
cases.push(
  ...over("join", joinInputs, (args) => path.join(...args)),
  ...over("normalize", [
    "", ".", "..", "/", "//", "///", "./", "../", "a", "a/", "a//", "a/b", "a/./b", "a/../b", "a/../../b", "/a/../../b",
    "/a/b/../../..", "./a/", "../a", "../../a/b/..", "a/b/../..", "a/b/../../", "a/b/../../..", ".../a", "a/...", "a/.../b",
    "/./", "/../", "/.", "/..", "//a//b//", "a/b//../c", "/foo/bar//baz/asdf/quux/..", "./..", "a\\b", " ", "a b/ c",
    "x/y/z/../../../..", "x/y/z/../../../../..", "/x/./y/../z/", "..a", "a..", "./.hidden", "é/../ö",
  ], (value) => path.normalize(value)),
  ...over("isAbsolute", ["", "/", "/a", "a", "./a", "//a", "\\a", "C:\\a", " /"], (value) => path.isAbsolute(value)),
  ...over(
    "resolve",
    [
      ["/a"], ["/a", "b"], ["/a", "/b"], ["/a", "../b"], ["/a/b", "../../.."], ["/a", ""], ["/a", "."], ["/", "a"], ["/a/", "b/"],
      ["a", "/b"], ["/a", "b", "c", "../d"], ["/foo/bar", "./baz"], ["/foo/bar", "..", "..", ".."], ["/a", "//b"],
      ["/a//b/./c/.."], ["/a", "..", ".."], ["/", ".."], ["/..", "a"], ["", "/a"], ["/a", "", ""], ["//"], ["/a/b/c", "../../../../x"],
    ] as string[][],
    (args) => path.resolve(...args),
  ),
  ["resolve relative to the working folder", () => {
    const here = path.resolve();
    return [
      path.isAbsolute(here), path.resolve("."), here === path.resolve(""), path.resolve("a") === `${here === "/" ? "" : here}/a`,
      path.relative(here, path.resolve("a/b/../c")), path.resolve(here, "x") === path.resolve("x"),
      path.resolve("/x", "..") === "/", path.relative(path.resolve("."), path.resolve("a", "b")),
      path.resolve("a", "..") === here, path.resolve("..") === path.dirname(here),
    ].map((value) => (typeof value === "string" && value.startsWith(here) ? "HERE" : value));
  }],
  ...over(
    "relative",
    [
      ["/a", "/a"], ["/a/b", "/a"], ["/a", "/a/b"], ["/a/b", "/a/c"], ["/a/b/c", "/a/d/e"], ["/", "/a"], ["/a", "/"],
      ["/a/b", "/"], ["/", "/"], ["/a/b/c", "/a/b/c/d/e"], ["/a/bc", "/a/b"], ["/a/b", "/a/bc"], ["/a/b", "/a/b/"],
      ["/a/b/", "/a/b"], ["/a/./b", "/a/b/../c"], ["/foo/bar/baz", "/foo/bar/baz/../qux"], ["/a//b", "/a/b/c"],
      ["/data/orandea/test/aaa", "/data/orandea/impl/bbb"], ["/var/lib", "/var"], ["/var", "/var/lib"], ["/", "/.."],
      ["/a", "/b/c/d"], ["/aaa/bbb", "/aaa/bbb/ccc"], ["/aaa/bbb", "/aaa/ccc"], ["/aaa/bbb", "/ccc"], ["/a/b", "/a/b.c"],
    ] as [string, string][],
    (pair) => path.relative(pair[0], pair[1]),
  ),
  ...over("toNamespacedPath", ["", "/a", "a", "C:\\a"], (value) => path.toNamespacedPath(value)),
);

const names = [
  "", "/", "//", "///", "a", "a/", "a//", "/a", "/a/", "//a", "a/b", "a/b/", "/a/b", "/a/b/", "/a/b//", "a/b/c.txt",
  "/a/b/c.txt", "c.txt", ".", "..", "...", "./", "../", "/.", "/..", ".hidden", "/.hidden", "a/.hidden", ".hidden.txt",
  "a.b.c", "a.b.", "a.", ".a.", "a..", "a...", "a/b.", "/a/b.c/", "x/.y/z", "x/y.z/", "x/y.z/.", "a b.c d", "é.ö", "..a", "a..b",
  "a/..", "a/../b.c", "/.a", "//..", "a\\b", "file.tar.gz", ".tar.gz", "..tar.gz", "a/b/.", "a/b//c.d///",
];
cases.push(
  ...over("dirname", names, (value) => path.dirname(value)),
  ...over("basename", names, (value) => path.basename(value)),
  ...over("extname", names, (value) => path.extname(value)),
  ...over("parse", names, (value) => path.parse(value)),
  ...over("format of parse", names, (value) => path.format(path.parse(value))),
  ...over(
    "basename suffix",
    [
      ["a/b.txt", ".txt"], ["a/b.txt", "b.txt"], ["a/b.txt", "txt"], ["a/b.txt", "x.txt"], ["a/b.txt", ""], ["a/b.txt", "a/b.txt"],
      ["b.txt", "b.txt"], ["b.txt", "bb.txt"], ["a/b.txt/", ".txt"], ["a/b.txt//", "t"], ["/a/b", "b"], ["/a/b", "/b"], ["/", "a"],
      ["", "a"], ["a", "a"], ["aaa", "aa"], ["aaa", "a"], ["a/aaa", "aaa"], ["abc", "bc"], ["abc", "ab"], ["abc", "c"],
      ["a/b/c.d", ".d"], ["x.y.z", ".y.z"], ["x.y.z", "y.z"], ["a.txt", undefined], ["//a//b.js//", ".js"], ["a/b", "/b"],
    ] as [string, string | undefined][],
    (pair) => path.basename(pair[0], pair[1]),
  ),
  ...over(
    "format",
    [
      {}, { dir: "/a" }, { root: "/" }, { base: "b" }, { name: "n" }, { name: "n", ext: ".e" }, { name: "n", ext: "e" },
      { dir: "/a", base: "b" }, { dir: "/a", name: "n", ext: ".e" }, { root: "/", base: "b" }, { root: "/", dir: "/", base: "b" },
      { root: "/", dir: "/a", base: "b" }, { dir: "/a", root: "/", name: "n" }, { dir: "", base: "b" }, { dir: "/a", base: "" },
      { base: "b", name: "n", ext: ".e" }, { dir: "a/", base: "b" }, { ext: ".e" }, { name: "", ext: "e" }, { dir: "/a", ext: "e" },
      { root: "", dir: "x", base: "y" }, { dir: 5 }, { name: 1 },
    ] as Record<string, unknown>[],
    (value) => path.format(value as FormatInputPathObject),
  ),
  ...over("format error", [null, undefined, 5, "a", [], true, () => 1], (value) => path.format(value as FormatInputPathObject)),
  ...over("string argument error", [undefined, null, 5, {}, [], true, 5n, Symbol("s"), () => 1, new Date(0), Object.create(null)], (value) => {
    const results: unknown[] = [];
    for (const call of [
      () => path.join(value as string),
      () => path.normalize(value as string),
      () => path.resolve("/", value as string),
      () => path.isAbsolute(value as string),
      () => path.relative(value as string, "/a"),
      () => path.relative("/a", value as string),
      () => path.dirname(value as string),
      () => path.basename(value as string),
      () => path.basename("a", value as string),
      () => path.extname(value as string),
      () => path.parse(value as string),
    ]) {
      try {
        results.push(call());
      } catch (error) {
        results.push(plain(error));
      }
    }
    return results;
  }),
  ...over("format of a string", ["a".repeat(40), 'a"b', "it's", "", "a".repeat(28), "a".repeat(29)], (value) => path.format(value as unknown as FormatInputPathObject)),
  ["path constants", () => [path.sep, path.delimiter, path.posix === path, path.posix.posix === path, typeof path.toNamespacedPath]],
);

const urlPaths = [
  "/a", "/a b", "/a#b", "/a?b", "/a%b", "/a%2fb", "/a\\b", "/a\nb", "/a\rb", "/a\tb", "/a~b", "/a[b]c", "/a^b", "/a|b", "/a{b}", '/a"b',
  "/a<b>", "/a`b", "/é", "/😀", "/\ud800", "/a:b@c", "/a;b,c=d&e+f!$'()*", "/a/", "/a//b", "/a/./b", "/a/../b", "/", "//", "/a/b/", "/a/..",
  "/a\u007fb", "/a\u0080b", "/\u0000", "/ ", "/a b/c d/", "/%", "/%41", "/100%", "/#", "/?", "/a?b#c", "/.", "/..", "/...", "/a/b\\",
  "/\\", "/a\\/b",
];
cases.push(
  ...over("pathToFileURL", urlPaths, (value) => {
    const url = pathToFileURL(value);
    return [url.href, url.pathname, url.protocol, url.host, url.search, url.hash, url instanceof URL];
  }),
  ["pathToFileURL relative", () => {
    const here = pathToFileURL(".").href;
    return [
      pathToFileURL("a").href === `${here.endsWith("/") ? here : `${here}/`}a`, pathToFileURL("").href === here,
      pathToFileURL("a/").href.endsWith("/a/"), pathToFileURL("./a/../b").href.endsWith("/b"),
      pathToFileURL("a b").href.endsWith("/a%20b"), here.startsWith("file:///"),
    ];
  }],
  ...over("pathToFileURL error", [undefined, null, 5, {}, new URL("file:///a")], (value) => pathToFileURL(value as string)),
  ...over(
    "fileURLToPath",
    [
      "file:///a", "file:///a%20b/c%2Fd", "file:///a%2fb", "file:///a%2Fb", "file:///a%252fb", "file://host/a", "file://localhost/a",
      "file://localhost", "file:///", "file://", "file:", "file:/a", "file:a", "http://x/a", "https://x/", "data:text/plain,a",
      "file:///a/%E0%A4%A", "file:///a/%E0%A4%A4", "file:///a/%ZZ", "file:///a/%", "file:///a%25b?q#h", "file:///%F0%9F%98%80",
      "file:///a%00b", "file:///a/../b", "file:///a/./b/", "file:///a//b", "file:///%7E", "file:///a%5Cb", "file:///a\\b", "FILE:///a",
      "file:///é", "file:///%C3%A9", "file:///a%23b", "file:///a%3Fb", "file:///a b", "not a url", "", "/a", "a:", "file://[::1]/a",
      "file://127.0.0.1/a", "file:///C:/a", "file:///%2f", "file:///%2", "file:///%2G",
    ],
    (value) => fileURLToPath(value),
  ),
  ...over("fileURLToPath of URL", ["file:///a b", "file:///x/../y", "file://host/a", "http://x/"], (value) => fileURLToPath(new URL(value))),
  ...over("fileURLToPath error", [undefined, null, 5, {}, [], true, Buffer.from("file:///a")], (value) => fileURLToPath(value as string)),
);

/** A log of the calls of the listeners that `make` adds. */
function logged(run: (emitter: EventEmitter, log: unknown[]) => unknown): () => unknown {
  return () => {
    const emitter = new EventEmitter();
    const log: unknown[] = [];
    const result = run(emitter, log);
    return [log, result];
  };
}

cases.push(
  ["events exports", () => [Object.keys(events).filter((name) => !["usingDomains", "captureRejectionSymbol", "captureRejections", "EventEmitterAsyncResource"].includes(name)).sort(), typeof EventEmitter, EventEmitter.name, EventEmitter.length, events.EventEmitter === EventEmitter, EventEmitter.EventEmitter === EventEmitter, EventEmitter.once === events.once, String(events.errorMonitor)]],
  ["events new fields", () => {
    const emitter = new EventEmitter();
    return [Object.keys(emitter), Object.getPrototypeOf(emitter._events), emitter._eventsCount, emitter._maxListeners, emitter.getMaxListeners(), emitter.eventNames()];
  }],
  ["events order and once", logged((emitter, log) => {
    emitter.on("a", (...args) => log.push(["on", ...args]));
    emitter.prependListener("a", () => log.push("prepend"));
    emitter.once("a", () => log.push("once"));
    emitter.prependOnceListener("a", () => log.push("prepend once"));
    return [emitter.emit("a", 1, 2), emitter.emit("a", 3), emitter.emit("b"), emitter.listenerCount("a"), emitter.rawListeners("a").length];
  })],
  ["events this and return", logged((emitter, log) => {
    emitter.on("a", function (this: unknown) { log.push(this === emitter); return 5; });
    return [emitter.emit("a"), emitter.addListener("a", () => {}) === emitter, emitter.off("a", () => {}) === emitter];
  })],
  ["events remove during emit", logged((emitter, log) => {
    const second = () => log.push("second");
    emitter.on("a", () => { log.push("first"); emitter.removeListener("a", second); emitter.on("a", () => log.push("added")); });
    emitter.on("a", second);
    emitter.emit("a");
    emitter.emit("a");
    return emitter.listenerCount("a");
  })],
  ["events remove the last added of two", logged((emitter, log) => {
    const listener = () => log.push("x");
    emitter.on("a", listener).on("a", () => log.push("y")).on("a", listener);
    emitter.removeListener("a", listener);
    emitter.emit("a");
    emitter.off("a", listener);
    return [emitter.listenerCount("a"), typeof emitter._events.a];
  })],
  ["events once removed before it fires", logged((emitter, log) => {
    const listener = () => log.push("never");
    emitter.once("a", listener);
    emitter.removeListener("a", listener);
    return [emitter.emit("a"), emitter.eventNames()];
  })],
  ["events newListener and removeListener", logged((emitter, log) => {
    emitter.on("newListener", (name, listener) => log.push(["new", name, typeof listener]));
    emitter.on("removeListener", (name, listener) => log.push(["remove", name, typeof listener]));
    const listener = () => {};
    emitter.once("a", listener);
    emitter.on("b", listener);
    emitter.emit("a");
    emitter.removeAllListeners("b");
    emitter.removeAllListeners();
    return [emitter.eventNames(), emitter.listeners("newListener").length];
  })],
  ["events newListener sees the unwrapped once", logged((emitter, log) => {
    const listener = () => {};
    emitter.on("newListener", (name, added) => log.push(added === listener));
    emitter.once("a", listener);
    return emitter.listeners("a")[0] === listener && emitter.rawListeners("a")[0] !== listener;
  })],
  ["events listeners and counts", logged((emitter) => {
    const listener = () => {};
    emitter.on("a", listener).once("a", listener).on(Symbol.for("s"), listener);
    return [emitter.listenerCount("a"), emitter.listenerCount("a", listener), emitter.listeners("a").length, emitter.eventNames().map(String), events.getEventListeners(emitter, "a").length];
  })],
  ["events error with an Error", () => new EventEmitter().emit("error", new TypeError("boom"))],
  ["events error with a string", () => new EventEmitter().emit("error", "text")],
  ["events error with a number", () => new EventEmitter().emit("error", 42)],
  ["events error with nothing", () => new EventEmitter().emit("error")],
  ["events error context", () => {
    try {
      new EventEmitter().emit("error", "text");
    } catch (error) {
      return (error as { context?: unknown }).context;
    }
  }],
  ["events error with a listener", logged((emitter, log) => {
    emitter.on("error", (error) => log.push((error as Error).message));
    return emitter.emit("error", new Error("handled"));
  })],
  ["events errorMonitor", logged((emitter, log) => {
    emitter.on(events.errorMonitor, (error) => log.push(["monitor", (error as Error).message]));
    try {
      emitter.emit("error", new Error("first"));
    } catch (error) {
      log.push(["threw", (error as Error).message]);
    }
    emitter.on("error", () => log.push("handled"));
    return emitter.emit("error", new Error("second"));
  })],
  ["events max listeners", () => {
    const emitter = new EventEmitter();
    const defaults = [EventEmitter.defaultMaxListeners, emitter.getMaxListeners()];
    emitter.setMaxListeners(1);
    return [defaults, emitter.getMaxListeners(), emitter._maxListeners, events.getMaxListeners(emitter)];
  }],
  ...over("events setMaxListeners", [-1, NaN, "5", 0, 2.5, Infinity], (value) => new EventEmitter().setMaxListeners(value as number).getMaxListeners()),
  ...over("events defaultMaxListeners", [-1, "x"], (value) => {
    EventEmitter.defaultMaxListeners = value as number;
  }),
  ...over("events bad listener", [undefined, null, "x", {}], (value) => new EventEmitter().on("a", value as () => void)),
  ...over("events once bad listener", [undefined, 5], (value) => new EventEmitter().once("a", value as () => void)),
  ...over("events remove bad listener", [undefined, "x"], (value) => new EventEmitter().removeListener("a", value as () => void)),
  ["events function constructor", () => {
    function Legacy(this: EventEmitter) {
      EventEmitter.call(this);
    }
    Object.setPrototypeOf(Legacy.prototype, EventEmitter.prototype);
    const legacy = new (Legacy as unknown as new () => EventEmitter)();
    const log: unknown[] = [];
    legacy.on("a", (value) => log.push(value));
    return [legacy.emit("a", 1), log, legacy instanceof EventEmitter, Object.keys(legacy)];
  }],
  ["events on is addListener", () => [EventEmitter.prototype.on === EventEmitter.prototype.addListener, EventEmitter.prototype.off === EventEmitter.prototype.removeListener, EventEmitter.prototype.on.name]],
  ["events once through an overridden on", () => {
    const log: string[] = [];
    class Stream extends EventEmitter {
      override on(name: string | symbol, listener: (...args: unknown[]) => void): this {
        log.push(`on:${String(name)}`);
        return super.on(name, listener);
      }
      override removeListener(name: string | symbol, listener: (...args: unknown[]) => void): this {
        log.push(`remove:${String(name)}`);
        return super.removeListener(name, listener);
      }
    }
    const stream = new Stream();
    stream.once("data", () => log.push("data"));
    stream.emit("data");
    stream.on("end", () => {});
    stream.removeAllListeners("end");
    return log;
  }],
  ["events a warned emitter", () => {
    const emitter = new EventEmitter();
    emitter.setMaxListeners(1);
    const listener = () => {};
    emitter.on("a", listener).on("a", listener).on("b", listener);
    emitter.removeAllListeners("a");
    return [emitter.eventNames(), emitter._eventsCount, Object.getOwnPropertySymbols(emitter._events).length];
  }],
  ["events error with an object", () => new EventEmitter().emit("error", { a: 1 })],
  ["events listenerCount with null", () => {
    const emitter = new EventEmitter().on("a", () => {});
    return [emitter.listenerCount("a", null as never), emitter.listenerCount("a", undefined), events.listenerCount(emitter, "a")];
  }],
  ["events init keeps a zero maximum out", () => {
    const emitter = Object.create(EventEmitter.prototype) as EventEmitter;
    emitter._maxListeners = 0;
    EventEmitter.init.call(emitter);
    return [Object.keys(emitter), emitter._maxListeners];
  }],
  ["events targets", () => {
    const target = new EventTarget();
    const listener = () => {};
    target.addEventListener("x", listener);
    events.setMaxListeners(3, target);
    const signal = new AbortController().signal;
    events.setMaxListeners(Infinity, signal);
    return [events.getMaxListeners(target), events.getEventListeners(target, "x").length, events.getEventListeners(target, "x")[0] === listener, events.getMaxListeners(new EventEmitter())];
  }],
  ...over("events bad emitter", [5, {}], (value) => events.getEventListeners(value as EventEmitter, "x")),
  ["events once with a bad emitter rejects", () => events.once(5 as unknown as EventEmitter, "x").catch(() => {}) instanceof Promise],
  ["events addAbortListener", () => {
    const controller = new AbortController();
    const log: unknown[] = [];
    const disposable = events.addAbortListener(controller.signal, () => log.push("aborted"));
    const kept = typeof disposable[Symbol.dispose];
    controller.abort();
    return [log, kept];
  }],
  ...over("events addAbortListener bad", [5, undefined], (value) => events.addAbortListener(value as AbortSignal, () => {})),
  ...over("events on bad options", [5, null, "x"], (value) => events.on(new EventEmitter(), "x", value as object)),
  ["events once bad options rejects", () => events.once(new EventEmitter(), "x", 5 as object).catch((error: Error & { code?: string }) => error.code) instanceof Promise],
  ["events defaultMaxListeners export stays", () => {
    const before = EventEmitter.defaultMaxListeners;
    EventEmitter.defaultMaxListeners = 4;
    const seen = [events.defaultMaxListeners, EventEmitter.defaultMaxListeners, new EventEmitter().getMaxListeners()];
    EventEmitter.defaultMaxListeners = before;
    return seen;
  }],
  ["events listenerCount of a target", () => {
    const target = new EventTarget();
    target.addEventListener("x", () => {});
    target.addEventListener("x", { handleEvent() {} });
    return events.listenerCount(target as unknown as EventEmitter, "x");
  }],
  ["events eventNames skips undefined", () => {
    const emitter = new EventEmitter().on("a", () => {}).on("b", () => {});
    (emitter._events as Record<string, unknown>).b = undefined;
    return emitter.eventNames();
  }],
  ["events once wrapper this", () => {
    const emitter = new EventEmitter();
    let seen: unknown;
    emitter.once("a", function (this: unknown) {
      seen = this === emitter;
    });
    (emitter.rawListeners("a")[0] as () => void).call({});
    return seen;
  }],
  ["events subclass", () => {
    class Child extends EventEmitter {
      value = 1;
    }
    const child = new Child();
    return [child instanceof EventEmitter, child.constructor.name, Object.keys(child), child.emit("x")];
  }],
);

export { cases };
