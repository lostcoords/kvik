import { readdir } from "node:fs/promises";

const folder: string = process.argv[2] ?? ".";
const entries = await readdir(folder, { withFileTypes: true });

for (const entry of entries) {
  console.log(`${entry.isDirectory() ? "dir " : "file"}  ${entry.name}`);
}
