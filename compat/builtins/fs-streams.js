// Read and write streams.
import fs from "node:fs";

const out = fs.createWriteStream("s.txt");
out.write("one\n");
out.write("two\n");
out.end("three\n");
await new Promise((resolve) => out.on("finish", resolve));
console.log(fs.readFileSync("s.txt", "utf8"));
const chunks = [];
const input = fs.createReadStream("s.txt", { encoding: "utf8" });
input.on("data", (chunk) => chunks.push(chunk));
await new Promise((resolve) => input.on("close", resolve));
console.log(JSON.stringify(chunks.join("").split("\n")));
