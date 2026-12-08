/**
 * The reader of fd 0 for `process.stdin` and `tty.ReadStream`: asynchronous reads that a pause cancels, so a paused
 * stdin keeps no read in flight, and the program can end.
 */

import * as native from "kvik:internal/process/native";
import type { Readable, ReadableOptions } from "node:stream";

/** The options of a `Readable` of fd 0, and the hook of its `pause`, which `attach` installs. */
export function stdinReader(): { options: ReadableOptions; attach: (stream: Readable) => void } {
  let reading = false;
  let epoch = 0;
  const options: ReadableOptions = {
    read(this: Readable) {
      if (reading || this.destroyed) return;
      reading = true;
      const current = ++epoch;
      native.processStdinRead().then(
        (chunk) => {
          if (current !== epoch) return;
          reading = false;
          if (!this.destroyed) this.push(chunk ?? null);
        },
        (error: Error) => {
          if (current !== epoch) return;
          reading = false;
          if (!this.destroyed) this.destroy(error);
        },
      );
    },
    destroy(error, callback) {
      epoch += 1;
      reading = false;
      native.processStdinClose();
      callback(error);
    },
  };
  const attach = (stream: Readable) => {
    stream.on("pause", () => {
      if (reading && !stream.destroyed) {
        epoch += 1;
        reading = false;
        (stream as unknown as { _readableState: { reading: boolean } })._readableState.reading = false;
        native.processStdinPause();
      }
    });
  };
  return { options, attach };
}
