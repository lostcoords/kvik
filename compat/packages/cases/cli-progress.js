// cli-progress: a bar that writes to a stream that is not a TTY.
import { Writable } from "node:stream";
import cliProgress from "cli-progress";

const chunks = [];
const stream = new Writable({
  write(chunk, encoding, callback) {
    chunks.push(chunk.toString());
    callback();
  },
});
const bar = new cliProgress.SingleBar(
  { stream, noTTYOutput: true, format: "{bar} {value}/{total}", forceRedraw: true },
  cliProgress.Presets.shades_classic,
);
bar.start(4, 0);
bar.update(2);
bar.increment();
bar.stop();
console.log(JSON.stringify(chunks.join("")));
