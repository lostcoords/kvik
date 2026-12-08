// Write and read files in the working folder with each encoding.
import fs from "node:fs";

fs.writeFileSync("a.txt", "héllo\nwörld\n");
console.log(fs.readFileSync("a.txt", "utf8"));
console.log(fs.readFileSync("a.txt"));
console.log(fs.readFileSync("a.txt", { encoding: "hex" }));
console.log(fs.readFileSync("a.txt", "base64"));
console.log(fs.readFileSync("a.txt", "latin1").length);
fs.writeFileSync("b.bin", new Uint8Array([0, 1, 2, 255]));
console.log(fs.readFileSync("b.bin"));
fs.writeFileSync("c.txt", Buffer.from("buffer"));
console.log(fs.readFileSync("c.txt", "utf8"));
fs.appendFileSync("c.txt", "+more");
console.log(fs.readFileSync("c.txt", "utf8"));
fs.writeFileSync("d.txt", "x", { flag: "a" });
fs.writeFileSync("d.txt", "y", { flag: "a" });
console.log(fs.readFileSync("d.txt", "utf8"));
console.log(fs.existsSync("a.txt"), fs.existsSync("missing.txt"));
