/** The text encodings of a `Buffer`: the bytes of a string and the string of bytes, as Node does them. */

/** The name of an encoding after `normalizeEncoding`. */
export type Encoding = "utf8" | "utf16le" | "latin1" | "ascii" | "base64" | "base64url" | "hex";

const NAMES: Readonly<Record<string, Encoding>> = {
  utf8: "utf8",
  "utf-8": "utf8",
  ucs2: "utf16le",
  "ucs-2": "utf16le",
  utf16le: "utf16le",
  "utf-16le": "utf16le",
  latin1: "latin1",
  binary: "latin1",
  ascii: "ascii",
  base64: "base64",
  base64url: "base64url",
  hex: "hex",
};

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { ignoreBOM: true });

/** The characters that one call of `String.fromCharCode` takes. */
const CHUNK = 4096;

/**
 * The string whose UTF-16 units are the items of `units`.
 *
 * @param units The units, each one below 65536.
 */
function charsOf(units: Uint8Array | Uint16Array): string {
  let text = "";
  for (let start = 0; start < units.length; start += CHUNK) {
    text += String.fromCharCode.apply(null, units.subarray(start, start + CHUNK) as unknown as number[]);
  }
  return text;
}

/**
 * The canonical encoding of `name`, or `undefined` when `name` is no encoding. The case does not matter.
 *
 * @param name The name of the encoding.
 */
export function encodingOf(name: unknown): Encoding | undefined {
  return NAMES[`${name}`.toLowerCase()];
}

/**
 * The bytes of `text` in `encoding`. A malformed text gives what Node gives: base64 skips a character that is no digit
 * and stops at `=`, and hex stops at the first pair that is no hex digits.
 *
 * @param text The string.
 * @param encoding The encoding.
 */
export function encode(text: string, encoding: Encoding): Uint8Array {
  switch (encoding) {
    case "utf8":
      return encoder.encode(text);
    case "utf16le": {
      const bytes = new Uint8Array(text.length * 2);
      for (let index = 0; index < text.length; index++) {
        const unit = text.charCodeAt(index);
        bytes[index * 2] = unit & 0xff;
        bytes[index * 2 + 1] = unit >> 8;
      }
      return bytes;
    }
    case "latin1":
    case "ascii": {
      const bytes = new Uint8Array(text.length);
      for (let index = 0; index < text.length; index++) bytes[index] = text.charCodeAt(index);
      return bytes;
    }
    case "base64":
    case "base64url":
      return fromBase64(text);
    case "hex":
      return fromHex(text);
  }
}

/**
 * The string of `bytes` in `encoding`. UTF-8 keeps a byte order mark and puts U+FFFD for each malformed sequence.
 *
 * @param bytes The bytes.
 * @param encoding The encoding.
 */
export function decode(bytes: Uint8Array, encoding: Encoding): string {
  switch (encoding) {
    case "utf8":
      return decoder.decode(bytes);
    case "utf16le": {
      const units = new Uint16Array(bytes.length >> 1);
      new Uint8Array(units.buffer).set(new Uint8Array(bytes.buffer, bytes.byteOffset, units.length * 2));
      return charsOf(units);
    }
    case "latin1":
    case "ascii": {
      const text = charsOf(new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.length));
      if (encoding === "latin1") return text;
      return text.replace(/[\x80-\xff]/g, (character) => String.fromCharCode(character.charCodeAt(0) & 0x7f));
    }
    case "base64":
      return bytes.toBase64();
    case "base64url":
      return bytes.toBase64({ alphabet: "base64url", omitPadding: true });
    case "hex":
      return bytes.toHex();
  }
}

/**
 * `text` with each UTF-16 unit above 0xFF cut to its low byte. Node decodes a base64 or hex text from the low bytes of
 * its units: U+0141 is `A`, and U+D83D is `=`.
 *
 * @param text The base64 or hex text.
 */
function lowBytes(text: string): string {
  return text.replace(/[\u0100-\uffff]/g, (unit) => String.fromCharCode(unit.charCodeAt(0) & 0xff));
}

/**
 * The bytes of a base64 or base64url text. Both alphabets are valid, a character outside them is skipped, and the first
 * `=` ends the text. A last digit with no byte and the bits of an incomplete last byte are dropped. A text that the
 * engine takes as it is goes the fast way.
 *
 * @param text The base64 text.
 */
function fromBase64(text: string): Uint8Array {
  try {
    return Uint8Array.fromBase64(text, { lastChunkHandling: "loose" });
  } catch {
    const bytes = lowBytes(text);
    const end = bytes.indexOf("=");
    const digits = (end === -1 ? bytes : bytes.slice(0, end))
      .replace(/[^A-Za-z0-9+/_-]/g, "")
      .replaceAll("-", "+")
      .replaceAll("_", "/");
    return Uint8Array.fromBase64(digits.length % 4 === 1 ? digits.slice(0, -1) : digits, {
      lastChunkHandling: "loose",
    });
  }
}

/**
 * The bytes of a hex text: each pair of hex digits is a byte. The bytes end before the first pair with a character
 * that is no hex digit, and a lone digit at the end is dropped. A text that the engine takes as it is goes the fast
 * way.
 *
 * @param text The hex text.
 */
function fromHex(text: string): Uint8Array {
  try {
    return Uint8Array.fromHex(text);
  } catch {
    const digits = lowBytes(text);
    const invalid = digits.search(/[^0-9a-fA-F]/);
    return Uint8Array.fromHex(digits.slice(0, (invalid === -1 ? digits.length : invalid) & ~1));
  }
}

/**
 * The number of bytes that `Buffer.byteLength` reports for `text` in `encoding`. For base64 it counts the digits,
 * without the `=` at the end.
 *
 * @param text The string.
 * @param encoding The encoding.
 */
export function byteLength(text: string, encoding: Encoding): number {
  switch (encoding) {
    case "utf8":
      return encoder.encode(text).length;
    case "utf16le":
      return text.length * 2;
    case "latin1":
    case "ascii":
      return text.length;
    case "hex":
      return text.length >>> 1;
    case "base64":
    case "base64url": {
      let digits = text.length;
      if (text.charCodeAt(digits - 1) === 0x3d) digits--;
      if (digits > 1 && text.charCodeAt(digits - 1) === 0x3d) digits--;
      return (digits * 3) >>> 2;
    }
  }
}
