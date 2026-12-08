import assert from "node:assert/strict";
import type { Buffer } from "node:buffer";
import { Readable, Transform, Writable } from "node:stream";
import { pipeline } from "node:stream/promises";

/** Uppercase chunks and append a marker when the stream finishes. */
class Uppercase extends Transform {
  override _transform(chunk: Buffer, _encoding: string, callback: (error?: Error | null) => void): void {
    this.push(chunk.toString().toUpperCase());
    callback();
  }

  override _flush(callback: (error?: Error | null) => void): void {
    this.push("!");
    callback();
  }
}

const chunks: string[] = [];
await pipeline(
  Readable.from(["a", "b"]),
  new Uppercase(),
  async function* (source) {
    for await (const chunk of source) yield String(chunk);
  },
  new Writable({
    write(chunk, _encoding, callback) {
      chunks.push(String(chunk));
      callback();
    },
  }),
);

const webStream = new ReadableStream<string>({
  start(controller) {
    controller.enqueue("web");
    controller.close();
  },
});
const reader = webStream.getReader();
const first = await reader.read();
assert.strictEqual(first.done, false);
chunks.push(first.value);
assert.strictEqual((await reader.read()).done, true);

const host = globalThis as typeof globalThis & { result: string };
host.result = chunks.join(" ");
