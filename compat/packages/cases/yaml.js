// yaml: parse and stringify, and documents.
import YAML from "yaml";

const value = YAML.parse("a: 1\nb:\n  - x\n  - y: true\nc: |\n  text\n  more\nd: null\n");
console.log(JSON.stringify(value));
console.log(YAML.stringify({ list: [1, "two", { three: 3 }], nested: { k: "v" }, multi: "a\nb" }));
const doc = YAML.parseDocument("a: 1 # comment\nb: [1, 2]\n");
doc.set("c", "new");
console.log(String(doc), doc.errors.length);
console.log(YAML.parseAllDocuments("---\na: 1\n---\nb: 2\n").length);
try {
  YAML.parse("a: [1");
} catch (error) {
  console.log(error.name, error.code);
}
