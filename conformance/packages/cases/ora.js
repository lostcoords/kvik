// ora: a spinner that writes to a stream that is not a TTY.
import { Writable } from "node:stream";
import ora from "ora";

const chunks = [];
const stream = new Writable({
  write(chunk, encoding, callback) {
    chunks.push(chunk.toString());
    callback();
  },
});
const spinner = ora({ text: "Loading", stream, isEnabled: false });
spinner.start();
spinner.text = "Still loading";
spinner.succeed("Done");
console.log(JSON.stringify(chunks.join("")), spinner.isSpinning);
