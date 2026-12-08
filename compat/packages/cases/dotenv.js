// dotenv: parse text and load a file into an environment object.
import fs from "node:fs";
import dotenv from "dotenv";

const parsed = dotenv.parse("A=1\nB='two words'\n# comment\nC=\"multi\\nline\"\nEMPTY=\nexport D=4\n");
console.log(JSON.stringify(parsed));
fs.writeFileSync(".env", "FROM_FILE=yes\nEXPANDED=${FROM_FILE}\n");
const target = {};
const result = dotenv.config({ path: ".env", processEnv: target, quiet: true });
console.log(JSON.stringify(result.parsed), JSON.stringify(target));
