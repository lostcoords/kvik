// js-yaml: load and dump.
import { dump, load } from "js-yaml";

console.log(JSON.stringify(load("a: 1\nb: [x, y]\nc:\n  d: true\n")));
console.log(dump({ list: [1, "two"], nested: { k: null } }));
try {
  load("a: [1");
} catch (error) {
  console.log(error.name, error.reason);
}
