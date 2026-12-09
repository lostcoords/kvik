import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";

export function todos(text: string): string[] {
  return text
    .split("\n")
    .map((line, index) => `${index + 1}: ${line.trim()}`)
    .filter((line) => /\b(TODO|FIXME)\b/.test(line));
}

export function catsay(text: string, face: string): string {
  const edge = "-".repeat(text.length + 2);

  return String.raw` ${edge}
< ${text} >
 ${edge}
   \
    \   /\_/\
       ( ${face} )
        > ♥ <`;
}

if (import.meta.main) {
  const folder = process.argv[2] ?? ".";
  const names = await readdir(folder, { recursive: true });
  let count = 0;

  for (const name of names.filter((name) => /\.[jt]s$/.test(name)).sort()) {
    for (const todo of todos(await readFile(join(folder, name), "utf8"))) {
      console.log(`${name}:${todo}`);
      count += 1;
    }
  }

  console.log(count ? catsay(`${count} TODO${count === 1 ? "" : "s"} left`, "o.o") : catsay("No TODOs. Nice!", "^.^"));
  process.exitCode = count ? 1 : 0;
}
