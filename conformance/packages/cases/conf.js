// conf: a config store in the working folder.
import Conf from "conf";

const config = new Conf({ projectName: "kvik-conformance", cwd: "." });
config.set("a.b", 1);
config.set({ list: [1, 2] });
console.log(JSON.stringify(config.store), config.get("a.b"), config.has("list"), config.get("none", "default"));
config.delete("a");
console.log(JSON.stringify(config.store), config.size, config.path.endsWith("config.json"));
const other = new Conf({ projectName: "kvik-conformance", cwd: ".", configName: "other" });
console.log(JSON.stringify(other.store));
