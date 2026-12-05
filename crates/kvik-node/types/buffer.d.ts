/**
 * Bytes, as `node:buffer` of Node gives them. A `Buffer` is a `Uint8Array`, so `subarray` and `slice` share the memory
 * of the buffer.
 * - A misuse throws the error of Node with its `code`, such as `ERR_INVALID_ARG_TYPE` and `ERR_OUT_OF_RANGE`.
 * - A buffer takes no memory from a shared pool: the `buffer` of a new `Buffer` is its own `ArrayBuffer`, with at least
 *   the bytes of the `Buffer`.
 * - `Buffer.from` of a string in `base64` or `base64url` takes both alphabets, skips each character that is no digit,
 *   and ends at the first `=`. `hex` ends before the first pair that is no hex digits.
 */
declare module "node:buffer" {
  /** The name of a text encoding of bytes. The case does not matter. */
  export type BufferEncoding =
    | "utf8"
    | "utf-8"
    | "utf16le"
    | "utf-16le"
    | "ucs2"
    | "ucs-2"
    | "latin1"
    | "binary"
    | "ascii"
    | "base64"
    | "base64url"
    | "hex";

  /** The bytes and their methods. */
  export interface Buffer extends Uint8Array<ArrayBuffer> {
    /** The text of the bytes from `start` to `end` in `encoding`. The default encoding is `utf8`. */
    toString: (encoding?: BufferEncoding, start?: number, end?: number) => string;
    /** The object that `JSON.stringify` writes: the type `Buffer` and the bytes. */
    toJSON: () => { type: "Buffer"; data: number[] };
    /** `other` has the same bytes. */
    equals: (other: Uint8Array) => boolean;
    /** The order of the bytes of `sourceStart` to `sourceEnd` against the bytes of `target` from `targetStart` to `targetEnd`: -1, 0, or 1. */
    compare: (
      target: Uint8Array,
      targetStart?: number,
      targetEnd?: number,
      sourceStart?: number,
      sourceEnd?: number,
    ) => -1 | 0 | 1;
    /** Copy the bytes of `sourceStart` to `sourceEnd` to `target` from `targetStart`. It gives the count of bytes copied. */
    copy: (target: Uint8Array, targetStart?: number, sourceStart?: number, sourceEnd?: number) => number;
    /** The bytes from `start` to `end` as a `Buffer` of the same memory. */
    slice: (start?: number, end?: number) => Buffer;
    /** The bytes from `start` to `end` as a `Buffer` of the same memory. */
    subarray: (start?: number, end?: number) => Buffer;
    /**
     * Write `string` in `encoding` from `offset`, with at most `length` bytes. It gives the count of bytes written. A
     * character of more bytes is written whole or not at all.
     */
    write: {
      (string: string, encoding?: BufferEncoding): number;
      (string: string, offset: number, encoding?: BufferEncoding): number;
      (string: string, offset: number, length: number, encoding?: BufferEncoding): number;
    };
    /** Fill the bytes from `offset` to `end` with `value`, repeated. A `string` is in `encoding`. */
    fill: {
      <T extends Buffer>(
        this: T,
        value: string | ArrayBufferView | number,
        offset?: number,
        end?: number,
        encoding?: BufferEncoding,
      ): T;
      <T extends Buffer>(this: T, value: string | ArrayBufferView | number, encoding: BufferEncoding): T;
    };
    /** The first index of `value` from `byteOffset`, or -1. A negative `byteOffset` counts from the end. */
    indexOf: {
      (value: string | number | Uint8Array, byteOffset?: number, encoding?: BufferEncoding): number;
      (value: string | number | Uint8Array, byteOffset: number, end: number, encoding?: BufferEncoding): number;
    };
    /** The last index of `value` that starts at or before `byteOffset`, or -1. */
    lastIndexOf: {
      (value: string | number | Uint8Array, byteOffset?: number, encoding?: BufferEncoding): number;
      (value: string | number | Uint8Array, byteOffset: number, end: number, encoding?: BufferEncoding): number;
    };
    /** `value` is in the buffer. */
    includes: {
      (value: string | number | Uint8Array, byteOffset?: number, encoding?: BufferEncoding): boolean;
      (value: string | number | Uint8Array, byteOffset: number, end: number, encoding?: BufferEncoding): boolean;
    };
    /** The `ArrayBuffer` of the bytes, as `buffer`. */
    readonly parent: ArrayBuffer | undefined;
    /** The offset of the bytes in `parent`, as `byteOffset`. */
    readonly offset: number;
    /** The text of the first `INSPECT_MAX_BYTES` bytes, such as `<Buffer 68 c3 a9>`. `console.log` shows it. */
    inspect: (depth?: number, options?: unknown) => string;
    /** The text of the bytes from `start` to `end` in the encoding of the name. A range out of the buffer throws. */
    utf8Slice: (start?: number, end?: number) => string;
    ucs2Slice: Buffer["utf8Slice"];
    latin1Slice: Buffer["utf8Slice"];
    asciiSlice: Buffer["utf8Slice"];
    hexSlice: Buffer["utf8Slice"];
    base64Slice: Buffer["utf8Slice"];
    base64urlSlice: Buffer["utf8Slice"];
    /** Write `string` in the encoding of the name from `offset`, with at most `length` bytes. It gives the count of bytes written. */
    utf8Write: (string: string, offset?: number, length?: number) => number;
    ucs2Write: Buffer["utf8Write"];
    latin1Write: Buffer["utf8Write"];
    asciiWrite: Buffer["utf8Write"];
    hexWrite: Buffer["utf8Write"];
    base64Write: Buffer["utf8Write"];
    base64urlWrite: Buffer["utf8Write"];
    /** Reverse the order of the bytes of each 16-bit, 32-bit, or 64-bit unit. The length must be a multiple of it. */
    swap16: () => this;
    swap32: () => this;
    swap64: () => this;

    /** Read the unsigned integer at `offset` with the byte order in the name. */
    readUInt8: (offset?: number) => number;
    readUInt16LE: (offset?: number) => number;
    readUInt16BE: (offset?: number) => number;
    readUInt32LE: (offset?: number) => number;
    readUInt32BE: (offset?: number) => number;
    /** Read the unsigned integer of `byteLength` bytes, from 1 to 6. */
    readUIntLE: (offset: number, byteLength: number) => number;
    readUIntBE: (offset: number, byteLength: number) => number;
    readUint8: Buffer["readUInt8"];
    readUint16LE: Buffer["readUInt16LE"];
    readUint16BE: Buffer["readUInt16BE"];
    readUint32LE: Buffer["readUInt32LE"];
    readUint32BE: Buffer["readUInt32BE"];
    readUintLE: Buffer["readUIntLE"];
    readUintBE: Buffer["readUIntBE"];
    /** Read the two's complement integer at `offset` with the byte order in the name. */
    readInt8: (offset?: number) => number;
    readInt16LE: (offset?: number) => number;
    readInt16BE: (offset?: number) => number;
    readInt32LE: (offset?: number) => number;
    readInt32BE: (offset?: number) => number;
    /** Read the two's complement integer of `byteLength` bytes, from 1 to 6. */
    readIntLE: (offset: number, byteLength: number) => number;
    readIntBE: (offset: number, byteLength: number) => number;
    /** Read the 64-bit integer at `offset` as a `bigint`. */
    readBigUInt64LE: (offset?: number) => bigint;
    readBigUInt64BE: (offset?: number) => bigint;
    readBigUint64LE: Buffer["readBigUInt64LE"];
    readBigUint64BE: Buffer["readBigUInt64BE"];
    readBigInt64LE: (offset?: number) => bigint;
    readBigInt64BE: (offset?: number) => bigint;
    /** Read the IEEE 754 number at `offset`. */
    readFloatLE: (offset?: number) => number;
    readFloatBE: (offset?: number) => number;
    readDoubleLE: (offset?: number) => number;
    readDoubleBE: (offset?: number) => number;

    /** Write the unsigned integer `value` at `offset`. It gives `offset` plus the count of bytes written. */
    writeUInt8: (value: number, offset?: number) => number;
    writeUInt16LE: (value: number, offset?: number) => number;
    writeUInt16BE: (value: number, offset?: number) => number;
    writeUInt32LE: (value: number, offset?: number) => number;
    writeUInt32BE: (value: number, offset?: number) => number;
    /** Write the unsigned integer `value` of `byteLength` bytes, from 1 to 6. */
    writeUIntLE: (value: number, offset: number, byteLength: number) => number;
    writeUIntBE: (value: number, offset: number, byteLength: number) => number;
    writeUint8: Buffer["writeUInt8"];
    writeUint16LE: Buffer["writeUInt16LE"];
    writeUint16BE: Buffer["writeUInt16BE"];
    writeUint32LE: Buffer["writeUInt32LE"];
    writeUint32BE: Buffer["writeUInt32BE"];
    writeUintLE: Buffer["writeUIntLE"];
    writeUintBE: Buffer["writeUIntBE"];
    /** Write the two's complement integer `value` at `offset`. */
    writeInt8: (value: number, offset?: number) => number;
    writeInt16LE: (value: number, offset?: number) => number;
    writeInt16BE: (value: number, offset?: number) => number;
    writeInt32LE: (value: number, offset?: number) => number;
    writeInt32BE: (value: number, offset?: number) => number;
    /** Write the two's complement integer `value` of `byteLength` bytes, from 1 to 6. */
    writeIntLE: (value: number, offset: number, byteLength: number) => number;
    writeIntBE: (value: number, offset: number, byteLength: number) => number;
    /** Write the 64-bit integer `value`. */
    writeBigUInt64LE: (value: bigint, offset?: number) => number;
    writeBigUInt64BE: (value: bigint, offset?: number) => number;
    writeBigUint64LE: Buffer["writeBigUInt64LE"];
    writeBigUint64BE: Buffer["writeBigUInt64BE"];
    writeBigInt64LE: (value: bigint, offset?: number) => number;
    writeBigInt64BE: (value: bigint, offset?: number) => number;
    /** Write the IEEE 754 number `value`. */
    writeFloatLE: (value: number, offset?: number) => number;
    writeFloatBE: (value: number, offset?: number) => number;
    writeDoubleLE: (value: number, offset?: number) => number;
    writeDoubleBE: (value: number, offset?: number) => number;
  }

  /** The constructor of `Buffer`. Its statics are not the ones of `Uint8Array`: `from` takes an encoding. */
  export interface BufferConstructor {
    /** A zeroed buffer of `size` bytes. Use `Buffer.alloc` or `Buffer.from`. */
    new (size: number): Buffer;
    new (data: ArrayLike<number>): Buffer;
    new (arrayBuffer: ArrayBufferLike, byteOffset?: number, length?: number): Buffer;
    new (text: string, encoding?: BufferEncoding): Buffer;
    readonly prototype: Buffer;
    /** A buffer that views `arrayBuffer` from `byteOffset` for `length` bytes, with the same memory. */
    from: {
      (arrayBuffer: ArrayBufferLike, byteOffset?: number, length?: number): Buffer;
      /** A buffer with a copy of the bytes of an array, or of an array-like, with each item as a byte. */
      (data: ArrayLike<number> | Iterable<number>): Buffer;
      /** A buffer with the object of `toJSON`. */
      (json: { readonly type: "Buffer"; readonly data: readonly number[] }): Buffer;
      /** A buffer with the bytes of `text` in `encoding`. The default encoding is `utf8`. */
      (text: string, encoding?: BufferEncoding): Buffer;
    };
    /** A buffer of the `items`, each one a byte. */
    of: (...items: number[]) => Buffer;
    /** A buffer of `size` bytes, zeroed or filled with `fill`, a string in `encoding`. */
    alloc: (size: number, fill?: string | Uint8Array | number, encoding?: BufferEncoding) => Buffer;
    /** A buffer of `size` bytes that is not filled. In kvik its bytes are zero. */
    allocUnsafe: (size: number) => Buffer;
    /** As `allocUnsafe`. */
    allocUnsafeSlow: (size: number) => Buffer;
    /** The bytes of `list` one after the other, as a buffer of `totalLength` bytes. The default is the sum of the lengths. */
    concat: (list: readonly Uint8Array[], totalLength?: number) => Buffer;
    /** `value` is a `Buffer`. */
    isBuffer: (value: unknown) => value is Buffer;
    /** `encoding` is the name of an encoding. */
    isEncoding: (encoding: unknown) => encoding is BufferEncoding;
    /** The count of bytes of `value`. A string counts in `encoding`. */
    byteLength: (value: string | ArrayBufferView | ArrayBufferLike, encoding?: BufferEncoding) => number;
    /** The order of two byte arrays: -1, 0, or 1. */
    compare: (first: Uint8Array, second: Uint8Array) => -1 | 0 | 1;
    /** A buffer with a copy of the bytes of the items of `view` from `offset`, at most `length` items. */
    copyBytesFrom: (view: ArrayBufferView, offset?: number, length?: number) => Buffer;
    /** The size of the pool in Node. It has no use here. */
    poolSize: number;
  }

  export const Buffer: BufferConstructor;

  /** The most bytes of a buffer. */
  export const kMaxLength: number;
  /** The most characters of a string. */
  export const kStringMaxLength: number;
  /** The count of bytes that the text of a `Buffer` shows. Set it with the default export. */
  export let INSPECT_MAX_BYTES: number;
  /** `kMaxLength` and `kStringMaxLength` by their names in Node. */
  export const constants: { readonly MAX_LENGTH: number; readonly MAX_STRING_LENGTH: number };

  /** `input` is all valid UTF-8. */
  export function isUtf8(input: ArrayBufferLike | ArrayBufferView): boolean;
  /** `input` has only bytes below 128. */
  export function isAscii(input: ArrayBufferLike | ArrayBufferView): boolean;

  /** The text of the base64 text `data`, as the Web `atob`. */
  export function atob(data: string): string;
  /** The base64 text of the text `data`, as the Web `btoa`. */
  export function btoa(data: string): string;

  const buffer: {
    readonly Buffer: BufferConstructor;
    readonly kMaxLength: number;
    readonly kStringMaxLength: number;
    INSPECT_MAX_BYTES: number;
    readonly constants: { readonly MAX_LENGTH: number; readonly MAX_STRING_LENGTH: number };
    readonly isUtf8: typeof isUtf8;
    readonly isAscii: typeof isAscii;
    readonly atob: typeof atob;
    readonly btoa: typeof btoa;
  };
  export default buffer;
}
