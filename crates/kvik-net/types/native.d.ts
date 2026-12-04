// The native module of `kvik:net`: the Unix sockets of crates/kvik-net/src/net.rs. A tuple argument crosses as JSON, so
// an `undefined` item reaches Rust as `null`, and an optional item can take `undefined`.

declare module "kvik:internal/net/native" {
  /** A connection to a Unix socket. When QuickJS frees it, the socket closes. */
  export interface NetConnection {
    readonly __netConnection: never;
  }

  /** A listener on a Unix socket. When QuickJS frees it, the listener closes and removes its socket file. */
  export interface NetListener {
    readonly __netListener: never;
  }

  /** Connect to the socket at `path`. A failure rejects with the record of `kvik:internal/errors`. */
  export function netConnect(path: string): Promise<NetConnection>;

  /**
   * The next chunk from the peer, or `undefined` at the end. It rejects as `netConnect` does, and a closed connection
   * with `{ cancelled: true }`.
   */
  export function netRead(connection: NetConnection): Promise<Uint8Array<ArrayBuffer> | undefined>;

  /** Write each byte of `bytes`. It rejects as `netRead` does. */
  export function netWrite(connection: NetConnection, bytes: Uint8Array): Promise<void>;

  /** Close `connection`. Each pending read and write then rejects with `{ cancelled: true }`. A second call does nothing. */
  export function netClose(connection: NetConnection): void;

  /** Listen at `path`. An existing path stays as it is. A failure throws the record of `kvik:internal/errors`. */
  export function netListen(path: string): NetListener;

  /** The next connection to `listener`. A closed listener rejects with `{ cancelled: true }`. */
  export function netAccept(listener: NetListener): Promise<NetConnection>;

  /**
   * Close `listener`, and remove its socket file. Each pending accept then rejects with `{ cancelled: true }`. A second
   * call does nothing. A failed removal throws the record of `kvik:internal/errors`.
   */
  export function netUnlisten(listener: NetListener): void;
}
