// The declaration of the public module `kvik:errors`.

/**
 * The error classes of `Deno.errors`, with the same names. `kvik:fs`, `kvik:net`, and `kvik:process` throw them. An
 * error of the operating system also has the POSIX name of the failure as `code`, such as `ENOENT`, as in Deno. A failure
 * without a class of its own is an `Error` with its `code`, and an invalid argument is a `TypeError`.
 */
declare module "kvik:errors" {
  /** The path, the file, the socket, or the program does not exist. */
  export class NotFound extends Error {}
  /** The operating system denied the access. */
  export class PermissionDenied extends Error {}
  /** No server listens at the address. */
  export class ConnectionRefused extends Error {}
  /** The peer reset the connection. */
  export class ConnectionReset extends Error {}
  /** The connection ended before it was ready. */
  export class ConnectionAborted extends Error {}
  /** The socket has no connection. */
  export class NotConnected extends Error {}
  /** A socket uses the address already. */
  export class AddrInUse extends Error {}
  /** The address is not on this machine. */
  export class AddrNotAvailable extends Error {}
  /** The peer closed its side of the connection. */
  export class BrokenPipe extends Error {}
  /** The path exists already. */
  export class AlreadyExists extends Error {}
  /** The data is not valid, such as bytes that are not UTF-8. */
  export class InvalidData extends Error {}
  /** The operation took too long. */
  export class TimedOut extends Error {}
  /** A close stopped the operation. */
  export class Interrupted extends Error {}
  /** The operation would block. */
  export class WouldBlock extends Error {}
  /** A write wrote no byte. */
  export class WriteZero extends Error {}
  /** The data ended too soon. */
  export class UnexpectedEof extends Error {}
  /** The connection or the listener is closed. */
  export class BadResource extends Error {}
  /** The path has too many symbolic links. */
  export class FilesystemLoop extends Error {}
  /** The path is a directory. */
  export class IsADirectory extends Error {}
  /** The network is not reachable. */
  export class NetworkUnreachable extends Error {}
  /** A part of the path is not a directory. */
  export class NotADirectory extends Error {}
}
