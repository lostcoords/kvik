// enquirer: create prompts from a stream of answers.
import { PassThrough } from "node:stream";
import Enquirer from "enquirer";

const input = new PassThrough();
input.isTTY = true;
input.setRawMode = () => input;
const output = new PassThrough();
const enquirer = new Enquirer({ stdin: input, stdout: output });
const answer = enquirer.prompt({ type: "input", name: "name", message: "Name?" });
setTimeout(() => input.write("kvik\r"), 50);
console.log(JSON.stringify(await answer));
