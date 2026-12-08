// ini: parse and stringify.
import ini from "ini";

const parsed = ini.parse(
  "; comment\nkey = value\nflag\nnum = 5\n[section]\na = 1\n[section.sub]\nb = two\narr[] = x\narr[] = y\n",
);
console.log(JSON.stringify(parsed));
console.log(ini.stringify({ top: "1", section: { a: "b", list: ["x", "y"] } }));
