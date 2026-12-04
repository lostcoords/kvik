// The native module of `kvik:net`: the Unix sockets of crates/kvik-net/src/net.rs. A tuple argument crosses as JSON, so
// an `undefined` item reaches Rust as `null`, and an optional item can take `undefined`.

declare module "kvik:internal/net/native" {
  import type { Operation } from "kvik:internal/native";

  /** A connection to a Unix socket. When QuickJS frees it, the socket closes. */
  export interface NetConnection {
    readonly __netConnection: never;
  }

  /** A listener on a Unix socket. When QuickJS frees it, the listener closes and removes its socket file. */
  export interface NetListener {
    readonly __netListener: never;
  }

  /**
   * Connect to the socket at `path`. A failure rejects with `{ code, message }`, where `code` is a POSIX name or
   * `undefined`. A stop rejects with `{ cancelled: true }`.
   */
  export function netConnect(path: string): Operation<NetConnection>;

  /** The next chunk from the peer, or `undefined` at the end. It rejects as `netConnect` does, and a closed connection as a stop. */
  export function netRead(connection: NetConnection): Promise<Uint8Array<ArrayBuffer> | undefined>;

  /** Write each byte of `bytes`. A closed connection rejects as a stop does. */
  export function netWrite(connection: NetConnection, bytes: Uint8Array): Promise<void>;

  /** Close `connection`. Each pending read and write then rejects as a stop does. */
  export function netClose(connection: NetConnection): void;

  /** Listen at `path`. An existing path stays as it is. A failure throws `{ code, message }`. */
  export function netListen(path: string): NetListener;

  /** The next connection to `listener`. A closed listener rejects as a stop does. */
  export function netAccept(listener: NetListener): Promise<NetConnection>;

  /**
   * Close `listener`, and remove its socket file. Each pending accept then rejects as a stop does. A second call does
   * nothing. A failed removal throws `{ code, message }`.
   */
  export function netUnlisten(listener: NetListener): void;
}
