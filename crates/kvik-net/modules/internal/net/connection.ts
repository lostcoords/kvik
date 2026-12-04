/** The connections and the listener of `kvik:net`, with the close rules of Deno. */

import { BadResource, Interrupted, type OsErrorRecord, osError } from "kvik:internal/errors";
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

/**
 * The error of a failed native: the error of its record, or `stopped` when a close stopped it.
 *
 * @param error What the native rejected or threw with.
 * @param stopped The error of an operation that a close stopped.
 * @returns The error that the script gets.
 */
export function netFailure(error: unknown, stopped: () => Error): unknown {
  if (typeof error !== "object" || error === null || error instanceof Error) return error;
  if ("cancelled" in error) return stopped();
  return osError(error as OsErrorRecord);
}

/** The error of a read or a write that a close stopped, as in Deno. */
function interrupted(): Error {
  return Object.assign(new Interrupted("operation canceled"), { code: "EINTR" });
}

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
  /** The stream closed or errored, so the controller takes no more calls. */
  #ended = false;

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
            this.#ended = true;
            throw netFailure(error, streamClosed);
          }
          if (chunk !== undefined) return controller.enqueue(chunk);
          // As in Deno, the end of the stream closes the connection.
          this.#ended = true;
          controller.close();
          this.#release();
        },
        // As in Deno, a cancel of the stream closes the connection.
        cancel: () => {
          this.#ended = true;
          this.#release();
        },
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
          throw netFailure(error, interrupted);
        },
      );
    this.#writing = written.catch(() => undefined);
    return written;
  }

  close(): void {
    if (this.#closed) throw badResource();
    this.#release();
    if (this.#ended) return;
    this.#ended = true;
    this.#controller?.error(streamClosed());
  }

  [Symbol.dispose](): void {
    if (!this.#closed) this.close();
  }

  /** Close the socket. Each pending read and write rejects with `Interrupted`. */
  #release(): void {
    if (this.#closed) return;
    this.#closed = true;
    netClose(this.#native);
  }
}

/** The error of a stream whose connection closed, as in Deno. */
function streamClosed(): Error {
  return new BadResource("The stream's underlying resource was closed or consumed");
}

/** The error of an accept on a closed listener, as in Deno. */
function listenerClosed(): Error {
  return new BadResource("Listener has been closed");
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
      throw netFailure(error, listenerClosed);
    }
  }

  async accept(): Promise<UnixConn> {
    if (this.#closed) throw listenerClosed();
    let native: NetConnection;
    try {
      native = await netAccept(this.#native);
    } catch (error) {
      throw netFailure(error, listenerClosed);
    }
    // A close can come after the native accept and before this check.
    if (this.#closed) {
      netClose(native);
      throw listenerClosed();
    }
    return new Connection(native);
  }

  close(): void {
    if (this.#closed) throw badResource();
    this.#closed = true;
    try {
      netUnlisten(this.#native);
    } catch (error) {
      throw netFailure(error, badResource);
    }
  }

  [Symbol.dispose](): void {
    if (!this.#closed) this.close();
  }
}
