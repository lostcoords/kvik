/** The globals of Node. */
declare var Buffer: typeof import("node:buffer").Buffer;
/** The bytes of a `Buffer`. */
type Buffer = import("node:buffer").Buffer;
/** The global object, as `globalThis`. */
declare var global: typeof globalThis;

declare namespace NodeJS {
  type ReadableStream = import("node:stream").ReadableStream;
  type WritableStream = import("node:stream").WritableStream;
  type ReadWriteStream = ReadableStream & WritableStream;
}
