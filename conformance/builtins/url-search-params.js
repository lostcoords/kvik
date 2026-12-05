// URLSearchParams.
const params = new URLSearchParams("a=1&b=2&a=3&c=%20x+y");
console.log(
  params.get("a"),
  JSON.stringify(params.getAll("a")),
  params.has("b"),
  params.get("none"),
  params.get("c"),
  params.size,
);
params.append("d", "é&=");
params.delete("b");
params.sort();
console.log(
  params.toString(),
  JSON.stringify([...params]),
  JSON.stringify([...params.keys()]),
  JSON.stringify([...params.values()]),
);
console.log(
  new URLSearchParams({ x: "1", y: "2" }).toString(),
  new URLSearchParams([["k", "v"]]).toString(),
  new URLSearchParams("?q=1").get("q"),
);
console.log(String(params));
params.forEach((value, key) => console.log(key, value));
