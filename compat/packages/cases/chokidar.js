// chokidar: watch a folder and see a file appear.
import fs from "node:fs";
import chokidar from "chokidar";

fs.mkdirSync("watched");
const watcher = chokidar.watch("watched", { ignoreInitial: true });
const events = [];
watcher.on("all", (event, file) => events.push(`${event} ${file}`));
await new Promise((resolve) => watcher.on("ready", resolve));
fs.writeFileSync("watched/new.txt", "x");
await new Promise((resolve) => setTimeout(resolve, 500));
await watcher.close();
console.log(JSON.stringify(events));
