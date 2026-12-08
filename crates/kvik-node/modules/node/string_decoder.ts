/**
 * The code of `node:string_decoder`: `StringDecoder`, which keeps the bytes of a character that a chunk splits until
 * the next chunk. Its declaration is `types/string_decoder.d.ts`.
 */

import { encodingOf } from "kvik:internal/node/encoding";
import { invalidArgType, unknownEncoding } from "kvik:internal/node/errors";
import { Buffer, type BufferEncoding } from "node:buffer";
import type * as Declared from "node:string_decoder";

/** Decode chunks of bytes to text, with the bytes of a split character kept for the next chunk. */
export class StringDecoder implements Declared.StringDecoder {
  readonly encoding: string;
  readonly #utf8: TextDecoder | undefined;
  /** The bytes of one whole unit: 3 for base64, 2 for UTF-16, else 1. */
  readonly #group: number;
  #rest: Buffer | undefined;

  constructor(encoding?: string) {
    const normalized = encodingOf(encoding || "utf8");
    if (normalized === undefined) throw unknownEncoding(encoding);
    this.encoding = normalized;
    if (normalized === "utf8") this.#utf8 = new TextDecoder("utf-8", { ignoreBOM: true });
    this.#group = normalized === "base64" || normalized === "base64url" ? 3 : normalized === "utf16le" ? 2 : 1;
  }

  write(buffer: string | ArrayBufferView): string {
    if (typeof buffer === "string") return buffer;
    if (!ArrayBuffer.isView(buffer)) {
      throw invalidArgType("buf", "an instance of Buffer, TypedArray, or DataView", buffer);
    }
    const bytes = Buffer.from(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    if (bytes.length === 0) return "";
    if (this.#utf8 !== undefined) return this.#utf8.decode(bytes, { stream: true });
    if (this.#group === 1) return bytes.toString(this.encoding as BufferEncoding);
    const all = this.#rest === undefined ? bytes : Buffer.concat([this.#rest, bytes]);
    let whole = all.length - (all.length % this.#group);
    if (this.#group === 2 && whole >= 2) {
      const last = all.readUInt16LE(whole - 2);
      if (last >= 0xd8_00 && last <= 0xdb_ff) whole -= 2;
    }
    this.#rest = whole < all.length ? Buffer.from(all.subarray(whole)) : undefined;
    return all.toString(this.encoding as BufferEncoding, 0, whole);
  }

  end(buffer?: string | ArrayBufferView): string {
    const head = buffer === undefined ? "" : this.write(buffer);
    if (this.#utf8 !== undefined) return head + this.#utf8.decode();
    const rest = this.#rest;
    this.#rest = undefined;
    if (rest === undefined || (this.#group === 2 && rest.length < 2)) return head;
    return head + rest.toString(this.encoding as BufferEncoding);
  }
}

const moduleObject: typeof Declared.default = { StringDecoder };
export default moduleObject;
