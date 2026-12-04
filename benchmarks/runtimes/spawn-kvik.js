import { Command } from "kvik:process";
const decoder = new TextDecoder();
let total = 0;
for (let i = 0; i < 20; i++) total += decoder.decode((await new Command("/bin/echo", { args: ["hi"] }).output()).stdout).length;
console.log(total);
