// @inquirer/prompts: answer an input prompt from a stream.
import { PassThrough } from "node:stream";
import { input } from "@inquirer/prompts";

const stream = new PassThrough();
const output = new PassThrough();
const answer = input({ message: "Name?" }, { input: stream, output });
setTimeout(() => stream.write("kvik\n"), 20);
console.log(JSON.stringify(await answer));
