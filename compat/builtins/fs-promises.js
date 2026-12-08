// node:fs/promises: the main calls and the shape of the errors.
import fs from "node:fs/promises";

await fs.mkdir("p/q", { recursive: true });
await fs.writeFile("p/q/f.txt", "promise");
console.log(await fs.readFile("p/q/f.txt", "utf8"));
await fs.appendFile("p/q/f.txt", "!");
console.log((await fs.readFile("p/q/f.txt")).toString());
console.log(JSON.stringify(await fs.readdir("p")));
console.log((await fs.stat("p/q/f.txt")).size);
await fs.rename("p/q/f.txt", "p/g.txt");
await fs.copyFile("p/g.txt", "p/h.txt");
console.log(JSON.stringify((await fs.readdir("p")).sort()));
await fs.access("p/g.txt");
try {
  await fs.readFile("missing");
} catch (error) {
  console.log(error.name, error.code, error.syscall, error.message);
}
try {
  await fs.access("missing");
} catch (error) {
  console.log(error.code);
}
await fs.rm("p", { recursive: true });
console.log((await fs.readdir(".")).includes("p"));
const handle = await fs.open("h.txt", "w+");
await handle.writeFile("handle");
console.log((await handle.stat()).size);
await handle.close();
console.log(await fs.readFile("h.txt", "utf8"));
