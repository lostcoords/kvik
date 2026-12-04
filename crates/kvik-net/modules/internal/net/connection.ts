/** The connections and the listener of `kvik:net`, with the close rules of Deno. */

import { BadResource, osError } from "kvik:internal/errors";
import {
  type NetConnection,
  type NetListener,
  netAccept,
  netClose,
  netListen,
  netRead,
  netUnlisten,
  netWrite,
} from "kvik:internal/net/native";
import { ReadableStream } from "kvik:internal/web/streams";
import type { UnixAddr, UnixConn, UnixListener } from "kvik:net";

/** The error of a call after a close, as in Deno. */
function badResource(): Error {
  return new BadResource("Bad resource ID");
}

export class Connection implements UnixConn {
  readonly readable: ReadableStream<Uint8Array<ArrayBuffer>>;
  readonly #native: NetConnection;
  /** The last write in the order of the calls. */
  #writing: Promise<unknown> = Promise.resolve();
  #controller: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>> | undefined;
  #closed = false;

  constructor(native: NetConnection) {
    this.#native = native;
    this.readable = new ReadableStream<Uint8Array<ArrayBuffer>>(
      {
        start: (controller: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>>) => {
          this.#controller = controller;
        },
        pull: async (controller: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>>) => {
          let chunk: Uint8Array<ArrayBuffer> | undefined;
          try {
            chunk = await netRead(this.#native);
          } catch (error) {
            throw osError(error);
          }
          if (chunk !== undefined) return controller.enqueue(chunk);
          // As in Deno, the end of the stream closes the connection.
          controller.close();
          this.#release();
        },
        // As in Deno, a cancel of the stream closes the connection.
        cancel: () => this.#release(),
      },
      // Each read pulls one chunk from the socket, so nothing waits in a queue.
      { highWaterMark: 0 },
    );
  }

  write(bytes: Uint8Array): Promise<number> {
    if (this.#closed) return Promise.reject(badResource());
    // The write waits for the writes before it, so it keeps its own copy of the bytes.
    const copy = bytes.slice();
    const written = this.#writing
      .then(() => netWrite(this.#native, copy))
      .then(
        () => copy.length,
        (error: unknown) => {
          throw osError(error);
        },
      );
    this.#writing = written.catch(() => undefined);
    return written;
  }

  close(): void {
    if (this.#closed) throw badResource();
    this.#release();
    // The error of a stream that already ended or failed does nothing.
    this.#controller?.error(new BadResource("The stream's underlying resource was closed or consumed"));
  }

  [Symbol.dispose](): void {
    if (!this.#closed) this.close();
  }

  /** Close the socket. Each pending read and write rejects with `Interrupted`. */
  #release(): void {
    this.#closed = true;
    netClose(this.#native);
  }
}

export class Listener implements UnixListener {
  readonly addr: UnixAddr;
  readonly #native: NetListener;
  #closed = false;

  constructor(path: string) {
    this.addr = { transport: "unix", path };
    try {
      this.#native = netListen(path);
    } catch (error) {
      throw osError(error);
    }
  }

  async accept(): Promise<UnixConn> {
    let native: NetConnection;
    try {
      native = await netAccept(this.#native);
    } catch (error) {
      throw osError(error);
    }
    // A close can come after the native accept and before this check.
    if (this.#closed) {
      netClose(native);
      throw new BadResource("Listener has been closed");
    }
    return new Connection(native);
  }

  close(): void {
    if (this.#closed) throw badResource();
    this.#closed = true;
    try {
      netUnlisten(this.#native);
    } catch (error) {
      throw osError(error);
    }
  }

  [Symbol.dispose](): void {
    if (!this.#closed) this.close();
  }
}
