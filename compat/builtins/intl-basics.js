// Intl: the formats that output depends on.
console.log(new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" }).format(1234.5));
console.log(new Intl.DateTimeFormat("en-US", { timeZone: "UTC" }).format(new Date(0)));
console.log((1_234_567.891).toLocaleString("en-US"), new Date(0).toLocaleDateString("en-US", { timeZone: "UTC" }));
console.log(
  new Intl.PluralRules("en").select(1),
  new Intl.ListFormat("en").format(["a", "b", "c"]),
  "a".localeCompare("b"),
);
console.log(typeof Intl.Segmenter);
