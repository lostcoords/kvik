// Regular expression and string features that CLI packages use.
const show = (...values) => console.log(values.map((value) => JSON.stringify(value)).join(" "));
show("a1b22c333".match(/\d+/g), "x".padStart(3, "ab"), "2020-01-02".match(/(?<y>\d+)-(?<m>\d+)/).groups.y);
show(
  [..."a1b2".matchAll(/\d/g)].map((m) => m.index),
  "aXbX".replaceAll("X", "-"),
  /(?<=a)b/.test("ab"),
  /\p{L}+/u.exec("héllo wörld")[0],
);
show(
  "abc".split(""),
  "a,b,,c".split(","),
  "tEsT".normalize("NFD").length,
  "é".normalize("NFD").length,
  "é" === "é".normalize(),
);
show(/[\u{1F600}]/u.test("😀"), "😀".length, [..."😀"].length, "😀".codePointAt(0), String.fromCodePoint(128_512));
show(/a.c/s.test("a\nc"), /^b/m.test("a\nb"), /a+/dgi.flags, /x/y.sticky, [.../(a)|(b)/.exec("b")]);
show(
  "line1\r\nline2\nline3".split(/\r?\n/),
  escape("é ü"),
  encodeURIComponent("a b&é"),
  decodeURIComponent("%E2%9C%93"),
  encodeURI("http://a/é b"),
);
