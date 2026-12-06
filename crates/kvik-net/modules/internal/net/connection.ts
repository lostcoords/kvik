/** The connections and the listener of `kvik:net`, with the close rules of Deno. */

import { BadResource } from "kvik:errors";
import { osError } from "kvik:internal/errors";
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
  #native: NetConnection | undefined;
  /** The last write in the order of the calls. */
  #writing: Promise<unknown> = Promise.resolve();
  /** The controller of `readable`, which the constructor sets because `start` runs in the `ReadableStream` constructor. */
  #controller!: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>>;
  #closed = false;

  constructor(native: NetConnection) {
    this.#native = native;
    this.readable = new ReadableStream<Uint8Array<ArrayBuffer>>(
      {
        start: (controller: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>>) => {
          this.#controller = controller;
        },
        pull: async (controller: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>>) => {
          const native = this.#native;
          if (native === undefined) throw badResource();
          let chunk: Uint8Array<ArrayBuffer> | undefined;
          try {
            chunk = await netRead(native);
          } catch (error) {
            throw osError(error);
          }
          if (chunk !== undefined) return controller.enqueue(chunk);
          controller.close();
          this.#release();
        },
        cancel: () => this.#release(),
      },
      { highWaterMark: 0 },
    );
  }

  write(bytes: Uint8Array): Promise<number> {
    if (this.#closed) return Promise.reject(badResource());
    const queuedBytes = bytes.slice();
    const native = this.#native;
    if (native === undefined) return Promise.reject(badResource());
    const written = this.#writing
      .then(() => netWrite(native, queuedBytes))
      .then(
        () => queuedBytes.length,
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
    this.#controller.error(new BadResource("The stream's underlying resource was closed or consumed"));
  }

  [Symbol.dispose](): void {
    if (!this.#closed) this.close();
  }

  /** Close the socket. Each pending read and write rejects with `Interrupted`. */
  #release(): void {
    this.#closed = true;
    const native = this.#native;
    this.#native = undefined;
    if (native !== undefined) netClose(native);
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
    if (this.#closed) throw new BadResource("Listener has been closed");
    let native: NetConnection;
    try {
      native = await netAccept(this.#native);
    } catch (error) {
      if (this.#closed) throw new BadResource("Listener has been closed");
      throw osError(error);
    }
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
