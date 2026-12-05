// @clack/prompts: the static messages of a flow.
import { Writable } from "node:stream";
import { intro, log, note, outro } from "@clack/prompts";

const chunks = [];
const output = new Writable({
  write(chunk, encoding, callback) {
    chunks.push(chunk.toString());
    callback();
  },
});
intro("start", { output });
log.info("information", { output });
log.success("it worked", { output });
note("body", "title", { output });
outro("end", { output });
console.log(JSON.stringify(chunks.join("")));
