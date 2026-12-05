// meow: parse flags with an explicit argument list.
import meow from "meow";

const cli = meow("Usage: tool <input>", {
  importMeta: import.meta,
  argv: ["file.txt", "--rainbow", "--name", "kvik", "-n", "3"],
  flags: {
    rainbow: { type: "boolean", shortFlag: "r" },
    name: { type: "string" },
    count: { type: "number", shortFlag: "n", default: 1 },
  },
});
console.log(JSON.stringify(cli.input), JSON.stringify(cli.flags), cli.showHelp.length);
