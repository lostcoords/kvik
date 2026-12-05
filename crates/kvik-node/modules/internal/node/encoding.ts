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

/** The value of each base64 character of both alphabets, and 255 for another byte. Node reads the low byte of a unit. */
const SEXTETS = new Uint8Array(256).fill(255);
const DIGITS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
for (let index = 0; index < DIGITS.length; index++) SEXTETS[DIGITS.charCodeAt(index)] = index;
SEXTETS[0x2d] = 62;
SEXTETS[0x5f] = 63;

/** The value of each hex digit, and 255 for another byte. */
const NIBBLES = new Uint8Array(256).fill(255);
const HEX_DIGITS = "0123456789abcdef";
for (let index = 0; index < HEX_DIGITS.length; index++) {
  NIBBLES[HEX_DIGITS.charCodeAt(index)] = index;
  NIBBLES[HEX_DIGITS.toUpperCase().charCodeAt(index)] = index;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { ignoreBOM: true });

/** The characters that one call of `String.fromCharCode` takes. */
const CHUNK = 4096;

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
      let text = "";
      const length = bytes.length >> 1;
      for (let start = 0; start < length; start += CHUNK) {
        const units: number[] = [];
        for (let index = start; index < Math.min(length, start + CHUNK); index++) {
          units.push((bytes[index * 2] as number) | ((bytes[index * 2 + 1] as number) << 8));
        }
        text += String.fromCharCode(...units);
      }
      return text;
    }
    case "latin1":
    case "ascii": {
      const mask = encoding === "ascii" ? 0x7f : 0xff;
      let text = "";
      for (let start = 0; start < bytes.length; start += CHUNK) {
        const units = Array.from(bytes.subarray(start, start + CHUNK), (byte) => byte & mask);
        text += String.fromCharCode(...units);
      }
      return text;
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
 * The bytes of a base64 or base64url text. A text that the engine takes as a whole goes the fast way. Both alphabets are valid, a character outside them is skipped, and the first
 * `=` ends the text. The bits of an incomplete last byte are dropped. As in Node, only the low byte of a UTF-16 unit
 * counts, so U+0141 is `A` and U+D83D is `=`.
 *
 * @param text The base64 text.
 */
function fromBase64(text: string): Uint8Array {
  for (const alphabet of ["base64", "base64url"] as const) {
    try {
      return Uint8Array.fromBase64(text, { alphabet, lastChunkHandling: "loose" });
    } catch {}
  }
  const bytes = new Uint8Array((text.length * 3) >> 2);
  let written = 0;
  let bits = 0;
  let count = 0;
  for (let index = 0; index < text.length; index++) {
    const code = text.charCodeAt(index) & 0xff;
    if (code === 0x3d) break;
    const sextet = SEXTETS[code] as number;
    if (sextet === 255) continue;
    bits = (bits << 6) | sextet;
    count += 6;
    if (count >= 8) {
      count -= 8;
      bytes[written++] = (bits >> count) & 0xff;
      bits &= (1 << count) - 1;
    }
  }
  return bytes.subarray(0, written);
}

/**
 * The bytes of a hex text: each pair of hex digits is a byte. The bytes end before the first pair with a character
 * that is no hex digit, and a lone digit at the end is dropped. As in Node, only the low byte of a UTF-16 unit counts.
 *
 * @param text The hex text.
 */
function fromHex(text: string): Uint8Array {
  if (text.length % 2 === 0) {
    try {
      return Uint8Array.fromHex(text);
    } catch {
      return decodeHex(text);
    }
  }
  return decodeHex(text);
}

/**
 * The bytes of the pairs of hex digits at the start of `text`.
 *
 * @param text The hex text.
 */
function decodeHex(text: string): Uint8Array {
  const bytes = new Uint8Array(text.length >> 1);
  let written = 0;
  for (; written < bytes.length; written++) {
    const high = NIBBLES[text.charCodeAt(written * 2) & 0xff] as number;
    const low = NIBBLES[text.charCodeAt(written * 2 + 1) & 0xff] as number;
    if (high === 255 || low === 255) break;
    bytes[written] = high * 16 + low;
  }
  return bytes.subarray(0, written);
}

/**
 * The number of bytes of `text` in UTF-8, with U+FFFD for a lone surrogate.
 *
 * @param text The string.
 */
export function utf8Length(text: string): number {
  let length = 0;
  for (let index = 0; index < text.length; index++) {
    const unit = text.charCodeAt(index);
    if (unit < 0x80) {
      length += 1;
    } else if (unit < 0x8_00) {
      length += 2;
    } else if (unit >= 0xd8_00 && unit < 0xdc_00 && (text.charCodeAt(index + 1) & 0xfc_00) === 0xdc_00) {
      length += 4;
      index += 1;
    } else {
      length += 3;
    }
  }
  return length;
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
      return utf8Length(text);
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
