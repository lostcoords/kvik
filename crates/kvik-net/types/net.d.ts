// The declaration of the public module `kvik:net`.

/**
 * Connections to Unix sockets and listeners on them. Each member has the name, the type, and the behavior of the same
 * member of `Deno.connect` and `Deno.listen`, and some members of Deno are missing.
 * - A failure throws the error of `kvik:errors` that Deno throws, such as `NotFound` or `AddrInUse`, with the POSIX name
 *   as `code`.
 * - A call after `close`, and a second `close`, throws `BadResource`. A close stops each pending read and write with
 *   `Interrupted`, and each pending accept with `BadResource`. `using` closes only an open connection or listener.
 * - To stop on an abort, close the connection in a listener of the signal, as in Deno.
 * - The close of the runtime closes each open connection and listener.
 * - The runtime sets no limit on the time or on the bytes.
 * - A relative `path` starts in the working folder of the process, as in Deno.
 */
declare module "kvik:net" {
  /** The address of a Unix socket. */
  export interface UnixAddr {
    readonly transport: "unix";
    /** The path of the socket, as the options of `listen` or `connect` give it. */
    readonly path: string;
  }

  /** The options of `connect`. */
  export interface UnixConnectOptions {
    /** The kind of socket. Only `"unix"` exists. */
    transport: "unix";
    /** The path of the socket. */
    path: string;
  }

  /** A connection to a Unix socket. `using` closes it. */
  export interface UnixConn extends Disposable {
    /**
     * The bytes from the peer, in chunks. The end of the peer ends the stream, and a close errors it with `BadResource`.
     * As in Deno, the end of the stream and a cancel of it close the connection.
     */
    readonly readable: ReadableStream<Uint8Array<ArrayBuffer>>;
    /**
     * Write `bytes`, and give the count of the written bytes. The writes run in the order of the calls. The count is
     * always the whole length; Deno can give less, so code for both loops until each byte is written.
     */
    write: (bytes: Uint8Array) => Promise<number>;
    /** Close the connection. A pending read or write rejects with `Interrupted`. A second close throws `BadResource`. */
    close: () => void;
  }

  /**
   * Connect to the socket at `options.path`. A missing path rejects with `NotFound`, and a path without a server with
   * `ConnectionRefused`.
   */
  export function connect(options: UnixConnectOptions): Promise<UnixConn>;

  /** The options of `listen`. */
  export interface UnixListenOptions {
    /** As in `UnixConnectOptions`. */
    transport: "unix";
    /** The path of the socket. */
    path: string;
  }

  /** A listener on a Unix socket. `using` closes it. */
  export interface UnixListener extends Disposable {
    /** The address of the socket of the listener. */
    readonly addr: UnixAddr;
    /**
     * The next connection. Several calls can wait at once. A close rejects each pending and later call with
     * `BadResource`. A failed call leaves the listener open.
     */
    accept: () => Promise<UnixConn>;
    /**
     * Close the listener and remove its socket file, as Deno does. Accepted connections stay open. A client loses its
     * connection when no `accept` gets it. A second close throws `BadResource`. A failed removal throws the error of
     * `kvik:errors`, and the caller removes the file.
     */
    close: () => void;
  }

  /**
   * Listen at `options.path`. A failure throws the error of `kvik:errors`.
   * - An existing path stays as it is, and the call throws `AddrInUse`. A crash leaves its socket file: `connect` then
   *   rejects with `ConnectionRefused`, and the caller can remove the file.
   * - Two runtimes at once, such as the old and the new runtime of a reload, need two paths.
   * - The umask sets the mode of the socket file, so the folder of the path controls who can connect.
   */
  export function listen(options: UnixListenOptions): UnixListener;
}
