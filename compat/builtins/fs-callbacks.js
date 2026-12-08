// The callback API of node:fs, and its order against promises and timers.
import fs from "node:fs";

fs.writeFile("cb.txt", "cb", (error) => {
  console.log("written", error);
  fs.readFile("cb.txt", "utf8", (error2, data) => {
    console.log("read", error2, data);
    fs.stat("missing", (error3, stats) => {
      console.log("stat", error3.code, stats);
      fs.readdir(".", (error4, names) => console.log("readdir", error4, JSON.stringify(names.sort())));
    });
  });
});
console.log("sync end");
