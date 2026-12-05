// lodash: common helpers.
import _ from "lodash";

console.log(
  JSON.stringify(_.chunk([1, 2, 3, 4, 5], 2)),
  _.camelCase("foo-bar baz"),
  JSON.stringify(_.groupBy([1.2, 1.5, 2.1], Math.floor)),
);
console.log(
  JSON.stringify(_.merge({ a: { b: 1 } }, { a: { c: 2 } })),
  _.get({ a: [{ b: 5 }] }, "a[0].b"),
  JSON.stringify(_.uniq([1, 2, 1])),
  _.isEqual({ a: [1] }, { a: [1] }),
);
console.log(
  _.template("hi <%= name %>")({ name: "you" }),
  JSON.stringify(_.pick({ a: 1, b: 2 }, ["a"])),
  _.debounce.length,
  _.capitalize("fRED"),
);
