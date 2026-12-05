/** The code of `node:buffer`. Its declaration is `types/buffer.d.ts`. */

import {
  decode,
  type Encoding,
  encode,
  byteLength as encodedLength,
  encodingOf,
  utf8Length,
} from "kvik:internal/node/encoding";
import {
  bufferOutOfBounds,
  coded,
  invalidArgType,
  invalidArgValue,
  invalidBufferSize,
  outOfRange,
  unknownEncoding,
} from "kvik:internal/node/errors";
import { validateInteger, validateNumber, validateString } from "kvik:internal/node/validators";
import type { BufferConstructor, BufferEncoding } from "node:buffer";

export const kMaxLength = 2 ** 31 - 1;
export const kStringMaxLength = 2 ** 30 - 1;
export const constants = Object.defineProperties(
  {},
  {
    MAX_LENGTH: { value: kMaxLength, writable: false, enumerable: true },
    MAX_STRING_LENGTH: { value: kStringMaxLength, writable: false, enumerable: true },
  },
) as { readonly MAX_LENGTH: number; readonly MAX_STRING_LENGTH: number };

/** The bytes of a `Buffer` that no value of an integer type shares: the scratch of the float reads and writes. */
const scratch = new DataView(new ArrayBuffer(8));

const WANTED_BYTES = "an instance of Buffer or Uint8Array";

/**
 * `value` is an `ArrayBuffer` or a `SharedArrayBuffer`.
 *
 * @param value The value to test.
 */
function isArrayBuffer(value: unknown): value is ArrayBuffer {
  const tag = Object.prototype.toString.call(value);
  return tag === "[object ArrayBuffer]" || tag === "[object SharedArrayBuffer]";
}

/**
 * Check an integer argument against its range, with the default range of an offset.
 *
 * @param value The argument.
 * @param name Its name in the message.
 * @param min The least value.
 * @param max The greatest value.
 */
function validateOffset(value: unknown, name: string, min = 0, max = kMaxLength): asserts value is number {
  validateInteger(value, name, min, max);
}

/**
 * The error for an access of a number outside a buffer: an offset that is no integer, a buffer that is too short, or an
 * offset out of range.
 *
 * @param value The offset or the byte length.
 * @param length The greatest valid value.
 * @param type The name of the argument, when it is not `offset`.
 */
function boundsError(value: unknown, length: number, type?: string): never {
  if (Math.floor(value as number) !== value) {
    validateNumber(value, type ?? "offset");
    throw outOfRange(type ?? "offset", "an integer", value);
  }
  if (length < 0) throw bufferOutOfBounds();
  throw outOfRange(type ?? "offset", `>= ${type ? 1 : 0} and <= ${length}`, value);
}

/**
 * Check that `size` bytes from `offset` are in `bytes`.
 *
 * @param bytes The bytes.
 * @param offset The offset of the argument.
 * @param size The count of bytes.
 */
function checkBounds(bytes: Uint8Array, offset: unknown, size: number): asserts offset is number {
  validateNumber(offset, "offset");
  if (bytes[offset] === undefined || bytes[offset + size - 1] === undefined) boundsError(offset, bytes.length - size);
}

/**
 * The integer of `size` bytes at `offset`.
 *
 * @param bytes The bytes.
 * @param offset The offset of the argument.
 * @param size The count of bytes, up to 6.
 * @param little The first byte is the least significant.
 * @param signed The bytes are a two's complement integer.
 */
function readInteger(bytes: Uint8Array, offset: unknown, size: number, little: boolean, signed: boolean): number {
  checkBounds(bytes, offset, size);
  let value = 0;
  for (let index = 0; index < size; index++) {
    value = value * 256 + (bytes[little ? offset + size - 1 - index : offset + index] as number);
  }
  return signed && value >= 2 ** (size * 8 - 1) ? value - 2 ** (size * 8) : value;
}

/**
 * Write the integer `value` of `size` bytes at `offset`.
 *
 * @param bytes The bytes.
 * @param input The value.
 * @param offset The offset of the argument.
 * @param size The count of bytes, up to 6.
 * @param little The first byte is the least significant.
 * @param signed The value is a two's complement integer.
 * @returns The offset after the bytes.
 */
function writeInteger(
  bytes: Uint8Array,
  input: unknown,
  offset: unknown,
  size: number,
  little: boolean,
  signed: boolean,
): number {
  const number = +(input as number);
  const min = signed ? -(2 ** (size * 8 - 1)) : 0;
  const max = signed ? 2 ** (size * 8 - 1) - 1 : 2 ** (size * 8) - 1;
  if (number > max || number < min) {
    let range = `>= ${min} and <= ${max}`;
    if (size > 4)
      range = signed ? `>= -(2 ** ${size * 8 - 1}) and < 2 ** ${size * 8 - 1}` : `>= 0 and < 2 ** ${size * 8}`;
    throw outOfRange("value", range, number);
  }
  checkBounds(bytes, offset, size);
  let rest = Math.trunc(number);
  if (rest < 0) rest += 2 ** (size * 8);
  for (let index = 0; index < size; index++) {
    bytes[little ? offset + index : offset + size - 1 - index] = rest % 256;
    rest = Math.floor(rest / 256);
  }
  return offset + size;
}

/**
 * The integer of 8 bytes at `offset`.
 *
 * @param bytes The bytes.
 * @param offset The offset of the argument.
 * @param little The first byte is the least significant.
 * @param signed The bytes are a two's complement integer.
 */
function readBigInteger(bytes: Uint8Array, offset: unknown, little: boolean, signed: boolean): bigint {
  checkBounds(bytes, offset, 8);
  let value = 0n;
  for (let index = 0; index < 8; index++) {
    value = (value << 8n) | BigInt(bytes[little ? offset + 7 - index : offset + index] as number);
  }
  return signed ? BigInt.asIntN(64, value) : value;
}

/**
 * Write the integer `value` of 8 bytes at `offset`.
 *
 * @param bytes The bytes.
 * @param value The value.
 * @param offset The offset of the argument.
 * @param little The first byte is the least significant.
 * @param signed The value is a two's complement integer.
 * @returns The offset after the bytes.
 */
function writeBigInteger(bytes: Uint8Array, value: unknown, offset: unknown, little: boolean, signed: boolean): number {
  const min = signed ? -(2n ** 63n) : 0n;
  const max = signed ? 2n ** 63n - 1n : 2n ** 64n - 1n;
  if ((value as bigint) > max || (value as bigint) < min) {
    const range = signed ? ">= -(2n ** 63n) and < 2n ** 63n" : ">= 0n and < 2n ** 64n";
    throw outOfRange("value", range, value);
  }
  checkBounds(bytes, offset, 8);
  let rest = BigInt.asUintN(64, value as bigint);
  for (let index = 0; index < 8; index++) {
    bytes[little ? offset + index : offset + 7 - index] = Number(rest & 0xffn);
    rest >>= 8n;
  }
  return offset + 8;
}

/**
 * The float of `size` bytes at `offset`.
 *
 * @param bytes The bytes.
 * @param offset The offset of the argument.
 * @param size 4 or 8.
 * @param little The first byte is the least significant.
 */
function readFloat(bytes: Uint8Array, offset: unknown, size: number, little: boolean): number {
  checkBounds(bytes, offset, size);
  for (let index = 0; index < size; index++) scratch.setUint8(index, bytes[offset + index] as number);
  return size === 4 ? scratch.getFloat32(0, little) : scratch.getFloat64(0, little);
}

/**
 * Write the float `value` of `size` bytes at `offset`.
 *
 * @param bytes The bytes.
 * @param value The value.
 * @param offset The offset of the argument.
 * @param size 4 or 8.
 * @param little The first byte is the least significant.
 * @returns The offset after the bytes.
 */
function writeFloat(bytes: Uint8Array, value: unknown, offset: unknown, size: number, little: boolean): number {
  const number = +(value as number);
  checkBounds(bytes, offset, size);
  if (size === 4) scratch.setFloat32(0, number, little);
  else scratch.setFloat64(0, number, little);
  for (let index = 0; index < size; index++) bytes[offset + index] = scratch.getUint8(index);
  return offset + size;
}

/**
 * The unsigned or signed integer of `byteLength` bytes at `offset`, for `readUIntLE` and the others.
 *
 * @param bytes The bytes.
 * @param offset The offset of the argument.
 * @param byteLength The count of bytes.
 * @param little The first byte is the least significant.
 * @param signed The bytes are a two's complement integer.
 */
function readVariable(
  bytes: Uint8Array,
  offset: unknown,
  byteLength: unknown,
  little: boolean,
  signed: boolean,
): number {
  if (offset === undefined) throw invalidArgType("offset", "of type number", offset);
  if (typeof byteLength !== "number" || !(byteLength >= 1 && byteLength <= 6) || !Number.isInteger(byteLength)) {
    boundsError(byteLength, 6, "byteLength");
  }
  return readInteger(bytes, offset, byteLength, little, signed);
}

/**
 * Write the integer `value` of `byteLength` bytes at `offset`, for `writeUIntLE` and the others.
 *
 * @param bytes The bytes.
 * @param value The value.
 * @param offset The offset of the argument.
 * @param byteLength The count of bytes.
 * @param little The first byte is the least significant.
 * @param signed The value is a two's complement integer.
 */
function writeVariable(
  bytes: Uint8Array,
  value: unknown,
  offset: unknown,
  byteLength: unknown,
  little: boolean,
  signed: boolean,
): number {
  if (offset === undefined) throw invalidArgType("offset", "of type number", offset);
  if (typeof byteLength !== "number" || !(byteLength >= 1 && byteLength <= 6) || !Number.isInteger(byteLength)) {
    boundsError(byteLength, 6, "byteLength");
  }
  return writeInteger(bytes, value, offset, byteLength, little, signed);
}

/**
 * The order of two byte arrays: -1, 0, or 1.
 *
 * @param first The first bytes.
 * @param second The second bytes.
 */
function compareBytes(first: Uint8Array, second: Uint8Array): -1 | 0 | 1 {
  const shared = Math.min(first.length, second.length);
  for (let index = 0; index < shared; index++) {
    const difference = (first[index] as number) - (second[index] as number);
    if (difference !== 0) return difference < 0 ? -1 : 1;
  }
  if (first.length === second.length) return 0;
  return first.length < second.length ? -1 : 1;
}

/**
 * The bytes of any `ArrayBufferView` as a `Uint8Array` of the same memory.
 *
 * @param view The view.
 */
function bytesOf(view: ArrayBufferView): Uint8Array {
  return new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
}

/**
 * The index of the first match of `needle` in `haystack` from `start`, or the last match at or before `start`. A match
 * of UTF-16 text sits at an even index.
 *
 * @param haystack The bytes to search.
 * @param needle The bytes to find.
 * @param offset The `byteOffset` of the call, an integer.
 * @param forward Search to the end, not to the start.
 * @param aligned The match is in units of two bytes.
 */
function indexOfBytes(
  haystack: Uint8Array,
  needle: Uint8Array,
  offset: number,
  forward: boolean,
  aligned: boolean,
): number {
  const length = haystack.length;
  let start: number;
  if (offset < 0) {
    if (offset + length >= 0) start = length + offset;
    else start = forward || needle.length === 0 ? 0 : -1;
  } else if (offset + needle.length <= length) {
    start = offset;
  } else if (needle.length === 0) {
    start = length;
  } else {
    start = forward ? -1 : length - 1;
  }
  if (needle.length === 0) return start;
  if (length === 0 || start <= -1) return -1;
  if ((forward && needle.length + start > length) || needle.length > length) return -1;
  const step = aligned ? 2 : 1;
  const size = aligned ? needle.length - (needle.length % 2) : needle.length;
  const limit = aligned ? length - (length % 2) : length;
  if (size === 0 || size > limit) return -1;
  const matchesAt = (index: number): boolean => {
    for (let inner = 0; inner < size; inner++) {
      if (haystack[index + inner] !== needle[inner]) return false;
    }
    return true;
  };
  let index = aligned ? start - (start % 2) : start;
  if (forward) {
    for (; index + size <= limit; index += step) if (matchesAt(index)) return index;
  } else {
    for (index = Math.min(index, limit - size); index >= 0; index -= step) if (matchesAt(index)) return index;
  }
  return -1;
}

/**
 * The index of `value` in `bytes` for `indexOf`, `lastIndexOf`, and `includes`.
 *
 * @param bytes The bytes to search.
 * @param value A number, a string, or bytes.
 * @param byteOffset Where the search starts, or the encoding.
 * @param end Where the search ends.
 * @param encoding The encoding of a string.
 * @param forward Search to the end, not to the start.
 */
function search(
  bytes: Uint8Array,
  value: unknown,
  byteOffset: unknown,
  end: unknown,
  encoding: unknown,
  forward: boolean,
): number {
  let name = encoding;
  let from = byteOffset;
  if (typeof from === "string") {
    name = from;
    from = undefined;
  }
  let offset = Number(from);
  if (offset > 0x7f_ff_ff_ff) offset = 0x7f_ff_ff_ff;
  else if (offset < -0x80_00_00_00) offset = -0x80_00_00_00;
  if (Number.isNaN(offset)) offset = forward ? 0 : bytes.length;
  offset = Math.trunc(offset);
  const limit =
    typeof end === "number" && !Number.isNaN(end) ? Math.min(Math.max(Math.trunc(end), 0), bytes.length) : bytes.length;
  const haystack = limit === bytes.length ? bytes : bytes.subarray(0, limit);
  if (typeof value === "number")
    return indexOfBytes(haystack, Uint8Array.of((value >>> 0) & 0xff), offset, forward, false);
  const kind = name === undefined ? "utf8" : encodingOf(name);
  if (typeof value === "string") {
    if (kind === undefined) throw unknownEncoding(name);
    return indexOfBytes(haystack, encode(value, kind), offset, forward, kind === "utf16le");
  }
  if (value instanceof Uint8Array) return indexOfBytes(haystack, value, offset, forward, kind === "utf16le");
  throw invalidArgType("value", `one of type number or string or ${WANTED_BYTES}`, value);
}

/**
 * Write the bytes of `text` in `encoding` to `bytes` from `offset`, at most `length` bytes. A character of more bytes
 * is written whole or not at all.
 *
 * @param bytes The target.
 * @param text The string.
 * @param offset Where to write.
 * @param length The most bytes.
 * @param encoding The encoding.
 * @returns The count of bytes written.
 */
function writeText(bytes: Uint8Array, text: unknown, offset: number, length: number, encoding: Encoding): number {
  if (typeof text !== "string") throw coded(TypeError, "ERR_INVALID_ARG_TYPE", "argument must be a string");
  let source = text;
  if (encoding === "utf8" || encoding === "latin1" || encoding === "ascii") source = text.slice(0, length);
  else if (encoding === "utf16le") source = text.slice(0, (length + 1) >> 1);
  else if (encoding === "hex") source = text.slice(0, length * 2);
  const encoded = encode(source, encoding);
  let count = Math.min(encoded.length, length);
  if (encoding === "utf8") {
    while (count > 0 && count < encoded.length && ((encoded[count] as number) & 0xc0) === 0x80) count--;
  } else if (encoding === "utf16le") {
    count -= count % 2;
  }
  bytes.set(encoded.subarray(0, count), offset);
  return count;
}

/**
 * The encoding of `name` for a method that takes a name, or a `TypeError` for an unknown one.
 *
 * @param name The name, `undefined` for UTF-8.
 */
function encodingOrThrow(name: unknown): Encoding {
  if (name === undefined) return "utf8";
  const encoding = encodingOf(name);
  if (encoding === undefined) throw unknownEncoding(name);
  return encoding;
}

/**
 * The index that `subarray` takes for `offset`: a negative one counts from the end, and the result is in `0..length`.
 *
 * @param offset The argument.
 * @param length The length of the buffer.
 */
function adjustOffset(offset: unknown, length: number): number {
  const integer = Math.trunc(offset as number);
  if (integer === 0) return 0;
  if (integer < 0) return Math.max(integer + length, 0);
  if (integer < length) return integer;
  return Number.isNaN(integer) ? 0 : length;
}

/**
 * Swap the bytes of each unit of `size` bytes.
 *
 * @param bytes The bytes.
 * @param size The size of a unit.
 */
function swap(bytes: Uint8Array, size: number): void {
  if (bytes.length % size !== 0) throw invalidBufferSize(`${size * 8}-bits`);
  for (let start = 0; start < bytes.length; start += size) {
    bytes.subarray(start, start + size).reverse();
  }
}

/** A `Uint8Array` with the methods of Node. `Buffer.prototype` is its prototype. */
class FastBuffer extends Uint8Array<ArrayBuffer> {
  declare readonly readUint8: FastBuffer["readUInt8"];
  declare readonly readUint16LE: FastBuffer["readUInt16LE"];
  declare readonly readUint16BE: FastBuffer["readUInt16BE"];
  declare readonly readUint32LE: FastBuffer["readUInt32LE"];
  declare readonly readUint32BE: FastBuffer["readUInt32BE"];
  declare readonly readUintLE: FastBuffer["readUIntLE"];
  declare readonly readUintBE: FastBuffer["readUIntBE"];
  declare readonly readBigUint64LE: FastBuffer["readBigUInt64LE"];
  declare readonly readBigUint64BE: FastBuffer["readBigUInt64BE"];
  declare readonly writeUint8: FastBuffer["writeUInt8"];
  declare readonly writeUint16LE: FastBuffer["writeUInt16LE"];
  declare readonly writeUint16BE: FastBuffer["writeUInt16BE"];
  declare readonly writeUint32LE: FastBuffer["writeUInt32LE"];
  declare readonly writeUint32BE: FastBuffer["writeUInt32BE"];
  declare readonly writeUintLE: FastBuffer["writeUIntLE"];
  declare readonly writeUintBE: FastBuffer["writeUIntBE"];
  declare readonly writeBigUint64LE: FastBuffer["writeBigUInt64LE"];
  declare readonly writeBigUint64BE: FastBuffer["writeBigUInt64BE"];

  constructor(source: number | ArrayLike<number> | ArrayBuffer, byteOffset?: number, length?: number) {
    super(source as ArrayBuffer, byteOffset, length);
  }

  /** The text of the bytes from `start` to `end`. It clamps the range, as Node does. */
  override toString(encoding?: unknown, start?: unknown, end?: unknown): string {
    const length = this.length;
    let from = Number(start ?? 0);
    if (from <= 0) from = 0;
    else if (from >= length) return "";
    else from = Math.trunc(from) || 0;
    const to = end === undefined || Number(end) > length ? length : Math.trunc(Number(end)) || 0;
    if (to <= from) return "";
    return decode(this.subarray(from, to), encodingOrThrow(encoding));
  }

  toJSON(): { type: "Buffer"; data: number[] } {
    return { type: "Buffer", data: Array.from(this) };
  }

  equals(other: unknown): boolean {
    if (!(other instanceof Uint8Array))
      throw invalidArgType("otherBuffer", "an instance of Buffer or Uint8Array", other);
    return this === other || compareBytes(this, other) === 0;
  }

  compare(
    target: unknown,
    targetStart?: unknown,
    targetEnd?: unknown,
    sourceStart?: unknown,
    sourceEnd?: unknown,
  ): -1 | 0 | 1 {
    if (!(target instanceof Uint8Array)) throw invalidArgType("target", WANTED_BYTES, target);
    let targetFrom = 0;
    if (targetStart !== undefined) {
      validateOffset(targetStart, "targetStart");
      targetFrom = targetStart;
    }
    let targetTo = target.length;
    if (targetEnd !== undefined) {
      validateOffset(targetEnd, "targetEnd", 0, target.length);
      targetTo = targetEnd;
    }
    let sourceFrom = 0;
    if (sourceStart !== undefined) {
      validateOffset(sourceStart, "sourceStart");
      sourceFrom = sourceStart;
    }
    let sourceTo = this.length;
    if (sourceEnd !== undefined) {
      validateOffset(sourceEnd, "sourceEnd", 0, this.length);
      sourceTo = sourceEnd;
    }
    if (sourceFrom >= sourceTo) return targetFrom >= targetTo ? 0 : -1;
    if (targetFrom >= targetTo) return 1;
    return compareBytes(this.subarray(sourceFrom, sourceTo), target.subarray(targetFrom, targetTo));
  }

  copy(target: unknown, targetStart?: unknown, sourceStart?: unknown, sourceEnd?: unknown): number {
    if (!ArrayBuffer.isView(target)) throw invalidArgType("target", WANTED_BYTES, target);
    const integer = (value: number): number => (Number.isInteger(value) ? value : Math.floor(value) || 0);
    let targetFrom = 0;
    if (targetStart !== undefined) {
      targetFrom = integer(Number(targetStart));
      if (targetFrom < 0) throw outOfRange("targetStart", ">= 0", targetFrom);
    }
    let sourceFrom = 0;
    if (sourceStart !== undefined) {
      sourceFrom = integer(Number(sourceStart));
      if (sourceFrom < 0 || sourceFrom > this.byteLength) {
        throw outOfRange("sourceStart", `>= 0 && <= ${this.byteLength}`, sourceFrom);
      }
    }
    let sourceTo = this.byteLength;
    if (sourceEnd !== undefined) {
      sourceTo = integer(Number(sourceEnd));
      if (sourceTo < 0) throw outOfRange("sourceEnd", ">= 0", sourceTo);
    }
    if (targetFrom >= target.byteLength || sourceFrom >= sourceTo) return 0;
    const count = Math.min(sourceTo - sourceFrom, target.byteLength - targetFrom, this.byteLength - sourceFrom);
    if (count <= 0) return 0;
    bytesOf(target).set(this.subarray(sourceFrom, sourceFrom + count), targetFrom);
    return count;
  }

  override subarray(start?: unknown, end?: unknown): FastBuffer {
    const from = adjustOffset(start, this.length);
    const to = end === undefined ? this.length : adjustOffset(end, this.length);
    return new FastBuffer(this.buffer, this.byteOffset + from, to > from ? to - from : 0);
  }

  override slice(start?: unknown, end?: unknown): FastBuffer {
    return this.subarray(start, end);
  }

  write(string: unknown, offset?: unknown, length?: unknown, encoding?: unknown): number {
    const size = this.length;
    if (offset === undefined) return writeText(this, string, 0, size, "utf8");
    let start: number;
    let count: number;
    let name = encoding;
    if (length === undefined && typeof offset === "string") {
      name = offset;
      count = size;
      start = 0;
    } else {
      validateOffset(offset, "offset", 0, size);
      start = offset;
      const remaining = size - start;
      if (length === undefined) {
        count = remaining;
      } else if (typeof length === "string") {
        name = length;
        count = remaining;
      } else {
        validateOffset(length, "length", 0, size);
        count = Math.min(length, remaining);
      }
    }
    return writeText(this, string, start, count, name ? encodingOrThrow(name) : "utf8");
  }

  override fill(value: unknown, offset?: unknown, end?: unknown, encoding?: unknown): this {
    let from = offset;
    let to = end;
    let name = encoding;
    let source = value;
    if (typeof source === "string") {
      if (from === undefined || typeof from === "string") {
        name = from;
        from = 0;
        to = this.length;
      } else if (typeof to === "string") {
        name = to;
        to = this.length;
      }
      const kind = name === undefined || name === "" || name === null ? "utf8" : encodingOf(name);
      if (kind === undefined) {
        validateString(name, "encoding");
        throw unknownEncoding(name);
      }
      const encoded = encode(source, kind);
      if (source.length === 0) source = 0;
      else if (encoded.length === 0) throw invalidArgValue("value", source);
      else source = encoded;
    } else {
      name = undefined;
    }
    if (from === undefined) {
      from = 0;
      to = this.length;
    } else {
      validateOffset(from, "offset");
      if (to === undefined) to = this.length;
      else validateOffset(to, "end", 0, this.length);
      if (from >= (to as number)) return this;
    }
    const first = from as number;
    const last = to as number;
    if (ArrayBuffer.isView(source)) {
      const pattern = bytesOf(source);
      if (pattern.length === 0) throw invalidArgValue("value", source);
      let filled = Math.min(pattern.length, last - first);
      this.set(pattern.subarray(0, filled), first);
      while (filled < last - first) {
        const count = Math.min(filled, last - first - filled);
        this.copyWithin(first + filled, first, first + count);
        filled += count;
      }
    } else {
      super.fill(typeof source === "number" ? source : (Number(source) >>> 0) & 255, first, last);
    }
    return this;
  }

  override indexOf(value: unknown, byteOffset?: unknown, end?: unknown, encoding?: unknown): number {
    return typeof end === "string"
      ? search(this, value, byteOffset, undefined, end, true)
      : search(this, value, byteOffset, end, encoding, true);
  }

  override lastIndexOf(value: unknown, byteOffset?: unknown, end?: unknown, encoding?: unknown): number {
    return typeof end === "string"
      ? search(this, value, byteOffset, undefined, end, false)
      : search(this, value, byteOffset, end, encoding, false);
  }

  override includes(value: unknown, byteOffset?: unknown, end?: unknown, encoding?: unknown): boolean {
    return this.indexOf(value, byteOffset, end, encoding) !== -1;
  }

  swap16(): this {
    swap(this, 2);
    return this;
  }

  swap32(): this {
    swap(this, 4);
    return this;
  }

  swap64(): this {
    swap(this, 8);
    return this;
  }

  readUInt8(offset: unknown = 0): number {
    return readInteger(this, offset, 1, true, false);
  }

  readUInt16LE(offset: unknown = 0): number {
    return readInteger(this, offset, 2, true, false);
  }

  readUInt16BE(offset: unknown = 0): number {
    return readInteger(this, offset, 2, false, false);
  }

  readUInt32LE(offset: unknown = 0): number {
    return readInteger(this, offset, 4, true, false);
  }

  readUInt32BE(offset: unknown = 0): number {
    return readInteger(this, offset, 4, false, false);
  }

  readUIntLE(offset: unknown, byteLength: unknown): number {
    return readVariable(this, offset, byteLength, true, false);
  }

  readUIntBE(offset: unknown, byteLength: unknown): number {
    return readVariable(this, offset, byteLength, false, false);
  }

  readInt8(offset: unknown = 0): number {
    return readInteger(this, offset, 1, true, true);
  }

  readInt16LE(offset: unknown = 0): number {
    return readInteger(this, offset, 2, true, true);
  }

  readInt16BE(offset: unknown = 0): number {
    return readInteger(this, offset, 2, false, true);
  }

  readInt32LE(offset: unknown = 0): number {
    return readInteger(this, offset, 4, true, true);
  }

  readInt32BE(offset: unknown = 0): number {
    return readInteger(this, offset, 4, false, true);
  }

  readIntLE(offset: unknown, byteLength: unknown): number {
    return readVariable(this, offset, byteLength, true, true);
  }

  readIntBE(offset: unknown, byteLength: unknown): number {
    return readVariable(this, offset, byteLength, false, true);
  }

  readBigUInt64LE(offset: unknown = 0): bigint {
    return readBigInteger(this, offset, true, false);
  }

  readBigUInt64BE(offset: unknown = 0): bigint {
    return readBigInteger(this, offset, false, false);
  }

  readBigInt64LE(offset: unknown = 0): bigint {
    return readBigInteger(this, offset, true, true);
  }

  readBigInt64BE(offset: unknown = 0): bigint {
    return readBigInteger(this, offset, false, true);
  }

  readFloatLE(offset: unknown = 0): number {
    return readFloat(this, offset, 4, true);
  }

  readFloatBE(offset: unknown = 0): number {
    return readFloat(this, offset, 4, false);
  }

  readDoubleLE(offset: unknown = 0): number {
    return readFloat(this, offset, 8, true);
  }

  readDoubleBE(offset: unknown = 0): number {
    return readFloat(this, offset, 8, false);
  }

  writeUInt8(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 1, true, false);
  }

  writeUInt16LE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 2, true, false);
  }

  writeUInt16BE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 2, false, false);
  }

  writeUInt32LE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 4, true, false);
  }

  writeUInt32BE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 4, false, false);
  }

  writeUIntLE(value: unknown, offset: unknown, byteLength: unknown): number {
    return writeVariable(this, value, offset, byteLength, true, false);
  }

  writeUIntBE(value: unknown, offset: unknown, byteLength: unknown): number {
    return writeVariable(this, value, offset, byteLength, false, false);
  }

  writeInt8(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 1, true, true);
  }

  writeInt16LE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 2, true, true);
  }

  writeInt16BE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 2, false, true);
  }

  writeInt32LE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 4, true, true);
  }

  writeInt32BE(value: unknown, offset: unknown = 0): number {
    return writeInteger(this, value, offset, 4, false, true);
  }

  writeIntLE(value: unknown, offset: unknown, byteLength: unknown): number {
    return writeVariable(this, value, offset, byteLength, true, true);
  }

  writeIntBE(value: unknown, offset: unknown, byteLength: unknown): number {
    return writeVariable(this, value, offset, byteLength, false, true);
  }

  writeBigUInt64LE(value: unknown, offset: unknown = 0): number {
    return writeBigInteger(this, value, offset, true, false);
  }

  writeBigUInt64BE(value: unknown, offset: unknown = 0): number {
    return writeBigInteger(this, value, offset, false, false);
  }

  writeBigInt64LE(value: unknown, offset: unknown = 0): number {
    return writeBigInteger(this, value, offset, true, true);
  }

  writeBigInt64BE(value: unknown, offset: unknown = 0): number {
    return writeBigInteger(this, value, offset, false, true);
  }

  writeFloatLE(value: unknown, offset: unknown = 0): number {
    return writeFloat(this, value, offset, 4, true);
  }

  writeFloatBE(value: unknown, offset: unknown = 0): number {
    return writeFloat(this, value, offset, 4, false);
  }

  writeDoubleLE(value: unknown, offset: unknown = 0): number {
    return writeFloat(this, value, offset, 8, true);
  }

  writeDoubleBE(value: unknown, offset: unknown = 0): number {
    return writeFloat(this, value, offset, 8, false);
  }
}

Object.defineProperty(FastBuffer.prototype, "toLocaleString", {
  value: FastBuffer.prototype.toString,
  writable: true,
  configurable: true,
});

/** The methods with `UInt` get a twin with `Uint`, as in Node. */
for (const name of Object.getOwnPropertyNames(FastBuffer.prototype)) {
  if (/^(read|write)(Big)?UInt/.test(name)) {
    const target = FastBuffer.prototype as unknown as Record<string, unknown>;
    Object.defineProperty(target, name.replace("UInt", "Uint"), {
      value: target[name],
      writable: true,
      configurable: true,
    });
  }
}

/**
 * A buffer of the bytes of `text` in the encoding `name`.
 *
 * @param text The string.
 * @param name The name of the encoding. A value that is no string means UTF-8.
 */
function fromString(text: string, name: unknown): FastBuffer {
  const encoding = !name || name === "utf8" || typeof name !== "string" ? "utf8" : encodingOf(name);
  if (encoding === undefined) throw unknownEncoding(name);
  const bytes = encode(text, encoding);
  return new FastBuffer(bytes.buffer as ArrayBuffer, bytes.byteOffset, bytes.length);
}

/**
 * A buffer that views `arrayBuffer`.
 *
 * @param arrayBuffer The memory.
 * @param byteOffset The offset of the view. `NaN` and no value mean 0.
 * @param length The length of the view. No value means to the end.
 */
function fromArrayBuffer(arrayBuffer: ArrayBuffer, byteOffset: unknown, length: unknown): FastBuffer {
  let offset = byteOffset === undefined ? 0 : +(byteOffset as number);
  if (Number.isNaN(offset)) offset = 0;
  const available = arrayBuffer.byteLength - offset;
  if (available < 0) throw bufferOutOfBounds("offset");
  let count: number | undefined;
  if (length !== undefined) {
    count = +(length as number);
    if (count > 0) {
      if (count > available) throw bufferOutOfBounds("length");
    } else {
      count = 0;
    }
  }
  return new FastBuffer(arrayBuffer, offset, count);
}

/**
 * A buffer with a copy of the items of `source`, each one as a byte.
 *
 * @param source An array-like.
 */
function fromArrayLike(source: ArrayLike<number>): FastBuffer {
  const bytes = new FastBuffer(Math.max(source.length, 0));
  bytes.set(source);
  return bytes;
}

/**
 * A buffer of the bytes of an array-like object, or of the object that `toJSON` gives.
 *
 * @param value The object.
 */
function fromObject(value: Record<string, unknown>): FastBuffer | undefined {
  if (value.length !== undefined || isArrayBuffer(value.buffer)) {
    return typeof value.length === "number" ? fromArrayLike(value as unknown as ArrayLike<number>) : new FastBuffer(0);
  }
  if (value.type === "Buffer" && Array.isArray(value.data)) return fromArrayLike(value.data as number[]);
  return undefined;
}

/**
 * A buffer of a string, an array, an `ArrayBuffer`, or an object that has one of them as its value.
 *
 * @param value The value.
 * @param encodingOrOffset The encoding of a string, or the offset in an `ArrayBuffer`.
 * @param length The length in an `ArrayBuffer`.
 */
function from(value: unknown, encodingOrOffset?: unknown, length?: unknown): FastBuffer {
  if (typeof value === "string") return fromString(value, encodingOrOffset);
  if (typeof value === "object" && value !== null) {
    if (isArrayBuffer(value)) return fromArrayBuffer(value, encodingOrOffset, length);
    const record = value as Record<string | symbol, unknown>;
    const unwrapped = typeof record.valueOf === "function" ? (record.valueOf as () => unknown)() : undefined;
    if (
      unwrapped !== undefined &&
      unwrapped !== null &&
      unwrapped !== value &&
      (typeof unwrapped === "string" || typeof unwrapped === "object")
    ) {
      return from(unwrapped, encodingOrOffset, length);
    }
    const bytes = fromObject(record);
    if (bytes) return bytes;
    const toPrimitive = record[Symbol.toPrimitive];
    if (typeof toPrimitive === "function") {
      const primitive = (toPrimitive as (hint: string) => unknown).call(value, "string");
      if (typeof primitive === "string") return fromString(primitive, encodingOrOffset);
    }
  }
  throw invalidArgType(
    "first argument",
    "of type string or an instance of Buffer, ArrayBuffer, or Array or an Array-like Object",
    value,
  );
}

/**
 * A buffer of the numbers `items`.
 *
 * @param items The bytes.
 */
function of(...items: number[]): FastBuffer {
  return fromArrayLike(items);
}

/**
 * A buffer of `size` bytes, zeroed or filled.
 *
 * @param size The count of bytes.
 * @param fill The value to repeat.
 * @param encoding The encoding of a string `fill`.
 */
function alloc(size: unknown, fill?: unknown, encoding?: unknown): FastBuffer {
  validateNumber(size, "size", 0, kMaxLength);
  const buffer = new FastBuffer(size);
  if (fill !== undefined && fill !== 0 && size > 0) buffer.fill(fill, 0, size, encoding);
  return buffer;
}

/**
 * A buffer of `size` bytes. Its bytes are zero, as for `alloc`.
 *
 * @param size The count of bytes.
 */
function allocUnsafe(size: unknown): FastBuffer {
  validateNumber(size, "size", 0, kMaxLength);
  return new FastBuffer(size);
}

/**
 * The bytes of `list` one after the other.
 *
 * @param list The byte arrays.
 * @param totalLength The length of the result. The default is the sum of the lengths.
 */
function concat(list: unknown, totalLength?: unknown): FastBuffer {
  if (!Array.isArray(list)) throw invalidArgType("list", "an instance of Array", list);
  for (let index = 0; index < list.length; index++) {
    if (!(list[index] instanceof Uint8Array)) throw invalidArgType(`list[${index}]`, WANTED_BYTES, list[index]);
  }
  const parts = list as Uint8Array[];
  let length = 0;
  if (totalLength === undefined) {
    for (const part of parts) length += part.length;
  } else {
    validateOffset(totalLength, "length");
    length = totalLength;
  }
  const result = new FastBuffer(length);
  let position = 0;
  for (const part of parts) {
    if (position + part.length > length) {
      result.set(part.subarray(0, length - position), position);
      break;
    }
    result.set(part, position);
    position += part.length;
  }
  return result;
}

/**
 * The count of bytes of a string in an encoding, or of a view or an `ArrayBuffer`.
 *
 * @param value The value.
 * @param encoding The encoding of a string. An unknown name means UTF-8.
 */
function byteLength(value: unknown, encoding?: unknown): number {
  if (typeof value !== "string") {
    if (ArrayBuffer.isView(value) || isArrayBuffer(value)) return value.byteLength;
    throw invalidArgType("string", "of type string or an instance of Buffer or ArrayBuffer", value);
  }
  if (value.length === 0) return 0;
  const kind = !encoding || encoding === "utf8" ? "utf8" : encodingOf(encoding);
  return kind === undefined ? utf8Length(value) : encodedLength(value, kind);
}

/**
 * A buffer with a copy of the bytes of the items of `view`.
 *
 * @param view A typed array.
 * @param offset The index of the first item.
 * @param length The most items.
 */
function copyBytesFrom(view: unknown, offset?: unknown, length?: unknown): FastBuffer {
  if (!ArrayBuffer.isView(view) || view instanceof DataView)
    throw invalidArgType("view", "an instance of TypedArray", view);
  const items = (view as unknown as { length: number }).length;
  if (items === 0) return new FastBuffer(0);
  let start = 0;
  let end = items;
  if (offset !== undefined) {
    validateInteger(offset, "offset", 0);
    if (offset >= items) return new FastBuffer(0);
    start = offset;
  }
  if (length !== undefined) {
    validateInteger(length, "length", 0);
    end = Math.min(start + length, items);
  }
  if (end <= start) return new FastBuffer(0);
  const size = view.byteLength / items;
  const bytes = new Uint8Array(view.buffer, view.byteOffset + start * size, (end - start) * size);
  return fromArrayLike(bytes);
}

/**
 * The deprecated constructor: a buffer of a size, or the `from` of the arguments.
 *
 * @param argument The size, or the value for `from`.
 * @param encodingOrOffset The encoding or the offset for `from`.
 * @param length The length for `from`.
 */
function BufferFunction(argument?: unknown, encodingOrOffset?: unknown, length?: unknown): FastBuffer {
  if (typeof argument === "number") {
    if (typeof encodingOrOffset === "string") throw invalidArgType("string", "of type string", argument);
    return alloc(argument);
  }
  return from(argument, encodingOrOffset, length);
}

const statics = {
  prototype: FastBuffer.prototype,
  from,
  of,
  alloc,
  allocUnsafe,
  allocUnsafeSlow: allocUnsafe,
  concat,
  isBuffer: (value: unknown): value is FastBuffer => value instanceof FastBuffer,
  isEncoding: (encoding: unknown): encoding is BufferEncoding =>
    typeof encoding === "string" && encoding.length !== 0 && encodingOf(encoding) !== undefined,
  byteLength,
  compare: (first: unknown, second: unknown): -1 | 0 | 1 => {
    if (!(first instanceof Uint8Array)) throw invalidArgType("buf1", WANTED_BYTES, first);
    if (!(second instanceof Uint8Array)) throw invalidArgType("buf2", WANTED_BYTES, second);
    return compareBytes(first, second);
  },
  copyBytesFrom,
  poolSize: 64 * 1024,
} satisfies Omit<BufferConstructor, never>;

Object.defineProperty(BufferFunction, "name", { value: "Buffer" });
Object.assign(BufferFunction, statics);
Object.setPrototypeOf(BufferFunction, Uint8Array);
Object.defineProperty(BufferFunction, Symbol.species, { get: () => FastBuffer, configurable: true });
Object.defineProperty(FastBuffer.prototype, "constructor", {
  value: BufferFunction,
  writable: true,
  configurable: true,
});

export const Buffer = BufferFunction as unknown as BufferConstructor;

/**
 * The bytes of `input`, an `ArrayBuffer` or a view.
 *
 * @param input The argument.
 */
function inputBytes(input: unknown): Uint8Array {
  if (isArrayBuffer(input)) return new Uint8Array(input);
  if (ArrayBuffer.isView(input)) return bytesOf(input);
  throw invalidArgType("input", "an instance of ArrayBuffer, Buffer, or TypedArray", input);
}

/**
 * `input` is all valid UTF-8.
 *
 * @param input An `ArrayBuffer` or a view.
 */
export function isUtf8(input: ArrayBufferLike | ArrayBufferView): boolean {
  const bytes = inputBytes(input);
  try {
    new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
    return true;
  } catch {
    return false;
  }
}

/**
 * `input` has only bytes below 128.
 *
 * @param input An `ArrayBuffer` or a view.
 */
export function isAscii(input: ArrayBufferLike | ArrayBufferView): boolean {
  return inputBytes(input).every((byte) => byte < 128);
}

const web = globalThis as unknown as { atob: (data: string) => string; btoa: (data: string) => string };
export const atob = web.atob;
export const btoa = web.btoa;

const buffer = { Buffer, kMaxLength, kStringMaxLength, constants, isUtf8, isAscii, atob, btoa };
export default buffer;
