/** The native module of `node:net`: TCP and Unix sockets. A failure rejects with the `Error` of Node. */

declare module "kvik:internal/net/native" {
  /** A connection. When QuickJS frees it, the socket closes. */
  export interface NetConnection {
    readonly __netConnection: never;
  }

  /** A listener. When QuickJS frees it, the listener closes and removes the file of a Unix socket. */
  export interface NetListener {
    readonly __netListener: never;
  }

  /** Connect to the Unix socket at `path`. */
  export function netConnect(path: string): Promise<NetConnection>;

  /** Connect to the first address of `host` that answers on `port`. A host without an address rejects with `ENOTFOUND`. */
  export function netConnectTcp(host: string, port: number): Promise<NetConnection>;

  /** The next chunk from the peer, or `undefined` at the end. */
  export function netRead(connection: NetConnection): Promise<Uint8Array<ArrayBuffer> | undefined>;

  /** Write each byte of `bytes`. */
  export function netWrite(connection: NetConnection, bytes: Uint8Array): Promise<void>;

  /** End the writes of `connection`: the peer reads its end. */
  export function netShutdown(connection: NetConnection): void;

  /** Close `connection`. Each pending read and write then rejects with an `Interrupted` record. A second call does nothing. */
  export function netClose(connection: NetConnection): void;

  /** The addresses of a TCP connection, or `undefined` for a Unix socket. */
  export function netAddress(connection: NetConnection):
    | {
        localAddress?: string;
        localPort?: number;
        localFamily?: string;
        remoteAddress?: string;
        remotePort?: number;
        remoteFamily?: string;
      }
    | undefined;

  /** Turn the delay of small writes off or on. It does nothing on a Unix socket. */
  export function netSetNoDelay(connection: NetConnection, noDelay: boolean): void;

  /** Turn keep-alive on or off, with the first probe after `delay` seconds. It does nothing on a Unix socket. */
  export function netSetKeepAlive(connection: NetConnection, enable: boolean, delay: number): void;

  /** Listen at `path`. An existing path throws `EADDRINUSE`. */
  export function netListen(path: string): NetListener;

  /** Listen on `port` of `host`, or of `::` and else `0.0.0.0` for `null`. Port 0 takes a free port. */
  export function netListenTcp(host: string | null, port: number): NetListener;

  /** The bound address, the path of a Unix socket, or `null` after the close. */
  export function netListenerAddress(
    listener: NetListener,
  ): { address: string; family: string; port: number } | string | null;

  /** The next connection to `listener`. A closed listener rejects with an `Interrupted` record. */
  export function netAccept(listener: NetListener): Promise<NetConnection>;

  /** Close `listener`, and remove the file of a Unix socket. A second call does nothing. */
  export function netUnlisten(listener: NetListener): void;
}
