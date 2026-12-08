// prompts: answers injected without a terminal.
import prompts from "prompts";

prompts.inject(["kvik", true, 3]);
const answers = await prompts([
  { type: "text", name: "name", message: "Name?" },
  { type: "confirm", name: "ok", message: "OK?" },
  { type: "number", name: "n", message: "N?" },
]);
console.log(JSON.stringify(answers));
