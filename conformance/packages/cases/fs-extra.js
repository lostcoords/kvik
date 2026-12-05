// fs-extra: ensure, copy, move, JSON, and remove.
import fse from "fs-extra";

await fse.ensureDir("a/b");
await fse.outputFile("a/b/f.txt", "content");
await fse.writeJson("a/data.json", { x: [1, 2] }, { spaces: 2 });
console.log(
  JSON.stringify(await fse.readJson("a/data.json")),
  await fse.pathExists("a/b/f.txt"),
  await fse.pathExists("none"),
);
await fse.copy("a", "copy");
await fse.move("copy/b/f.txt", "moved.txt");
console.log(fse.readFileSync("moved.txt", "utf8"), JSON.stringify((await fse.readdir("copy")).sort()));
await fse.emptyDir("copy");
await fse.remove("a");
console.log(JSON.stringify(fse.readdirSync("copy")), fse.existsSync("a"));
