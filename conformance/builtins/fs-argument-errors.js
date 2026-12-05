// Errors that fs throws before it touches the disk.
import fs from "node:fs";

/** Run `run` and print the error. */
function show(label, run) {
  try {
    run();
    console.log(label, "no error");
  } catch (error) {
    console.log(label, error.name, error.code, error.message);
  }
}

show("path object", () => fs.readFileSync({}));
show("path null", () => fs.readFileSync(null));
show("data number", () => fs.writeFileSync("x", 5));
show("encoding", () => fs.readFileSync("x", "nope"));
show("callback", () => fs.readFile("x", "utf8"));
show("mkdir mode", () => fs.mkdirSync("x", { mode: "zz" }));
