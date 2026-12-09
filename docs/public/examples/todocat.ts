import fs from "node:fs/promises";

export function cat(face: string, text: string) {
  return String.raw` /\_/\
( ${face} ) ${text}
 > ^ <`;
}

if (import.meta.main) {
  process.chdir(process.argv[2] ?? ".");
  const names = await fs.readdir(".", {
    recursive: true,
  });
  let count = 0;

  for (const name of names) {
    if (!name.endsWith(".ts")) continue;
    const text = await fs.readFile(name, "utf8");
    for (const line of text.split("\n")) {
      if (!line.includes("TODO")) continue;
      console.log(`${name}: ${line.trim()}`);
      count += 1;
    }
  }

  const face = count > 0 ? "o.o" : "^.^";
  console.log(cat(face, `${count} TODOs left`));
  if (count > 0) process.exitCode = 1;
}
