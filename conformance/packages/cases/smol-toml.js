// smol-toml: parse and stringify.
import { parse, stringify } from "smol-toml";

const parsed = parse(
  'title = "T"\nn = 5\nf = 1.5\nd = 1979-05-27\narr = [1, 2]\n[table]\nkey = "v"\n[[items]]\nid = 1\n[[items]]\nid = 2\n',
);
console.log(JSON.stringify(parsed, (key, value) => (typeof value === "bigint" ? Number(value) : value)));
console.log(stringify({ a: 1, b: "two", c: { d: [1, 2] }, e: [{ f: 1 }] }));
