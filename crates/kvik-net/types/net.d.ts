/**
 * TCP and Unix sockets, as `node:net` of Node. A failure is the `Error` of Node with `code`, `errno`, `syscall`, and the
 * address, such as `connect ECONNREFUSED 127.0.0.1:1`. A pending read or a listening server keeps the process alive, and
 * `ref` and `unref` change nothing yet.
 */
declare module "node:net" {
  import { EventEmitter } from "node:events";
  import { Duplex } from "node:stream";

  interface AddressInfo {
    address: string;
    family: string;
    port: number;
  }

  interface SocketOptions {
    allowHalfOpen?: boolean;
    readable?: boolean;
    writable?: boolean;
  }

  interface ConnectOptions {
    port?: number;
    host?: string;
    path?: string;
    timeout?: number;
    noDelay?: boolean;
    keepAlive?: boolean;
    keepAliveInitialDelay?: number;
  }

  /** A TCP or Unix socket: a `Duplex` whose writes go to the peer and whose reads come from it. */
  export class Socket extends Duplex {
    constructor(options?: SocketOptions);
    connecting: boolean;
    bytesRead: number;
    readonly bytesWritten: number;
    readonly pending: boolean;
    readonly readyState: string;
    readonly localAddress: string | undefined;
    readonly localPort: number | undefined;
    readonly localFamily: string | undefined;
    readonly remoteAddress: string | undefined;
    readonly remotePort: number | undefined;
    readonly remoteFamily: string | undefined;
    /** Connect to a path, or to a host and a port; `connect` follows. */
    connect(options: ConnectOptions, connectionListener?: () => void): this;
    connect(port: number, host?: string, connectionListener?: () => void): this;
    connect(path: string, connectionListener?: () => void): this;
    /** Emit `timeout` after `timeout` milliseconds without a read or a write; 0 turns it off. */
    setTimeout(timeout: number, callback?: () => void): this;
    setNoDelay(noDelay?: boolean): this;
    setKeepAlive(enable?: boolean, initialDelay?: number): this;
    address(): AddressInfo | Record<string, never>;
    ref(): this;
    unref(): this;
  }

  interface ServerOptions {
    allowHalfOpen?: boolean;
    pauseOnConnect?: boolean;
  }

  interface ListenOptions {
    port?: number | string;
    host?: string;
    path?: string;
    backlog?: number;
  }

  /** A server of TCP or Unix sockets: it emits a `Socket` as `connection` for each peer. */
  export class Server extends EventEmitter {
    constructor(options?: ServerOptions | ((socket: Socket) => void), connectionListener?: (socket: Socket) => void);
    maxConnections: number | undefined;
    readonly listening: boolean;
    /** Listen on a port and a host, on a path, or on a free port; `listening` or `error` follows. */
    listen(port?: number | string, host?: string, backlog?: number, listeningListener?: () => void): this;
    listen(port?: number | string, host?: string, listeningListener?: () => void): this;
    listen(port?: number | string, listeningListener?: () => void): this;
    listen(path: string, listeningListener?: () => void): this;
    listen(options: ListenOptions, listeningListener?: () => void): this;
    listen(listeningListener?: () => void): this;
    /** Stop listening; `close` follows once every connection closed. */
    close(callback?: (error?: Error | null) => void): this;
    address(): AddressInfo | string | null;
    getConnections(callback: (error: Error | null, count: number) => void): this;
    ref(): this;
    unref(): this;
    [Symbol.asyncDispose](): Promise<void>;
  }

  /** A new `Socket` that connects. */
  export function connect(options: ConnectOptions & SocketOptions, connectionListener?: () => void): Socket;
  export function connect(port: number, host?: string, connectionListener?: () => void): Socket;
  export function connect(path: string, connectionListener?: () => void): Socket;
  export { connect as createConnection, Socket as Stream };
  /** A new `Server`, with `connectionListener` for its `connection` event. */
  export function createServer(
    options?: ServerOptions | ((socket: Socket) => void),
    connectionListener?: (socket: Socket) => void,
  ): Server;
  /** 4 for an IPv4 address, 6 for an IPv6 address, and 0 for anything else. */
  export function isIP(input: unknown): number;
  export function isIPv4(input: unknown): boolean;
  export function isIPv6(input: unknown): boolean;

  const net: {
    Socket: typeof Socket;
    Stream: typeof Socket;
    Server: typeof Server;
    connect: typeof connect;
    createConnection: typeof connect;
    createServer: typeof createServer;
    isIP: typeof isIP;
    isIPv4: typeof isIPv4;
    isIPv6: typeof isIPv6;
  };
  export default net;
}
