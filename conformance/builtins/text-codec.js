// TextEncoder, TextDecoder, atob, and btoa with UTF-8.
const encoder = new TextEncoder();
console.log(encoder.encode("héllo ✓ 😀"), encoder.encoding);
const decoder = new TextDecoder();
console.log(decoder.decode(new Uint8Array([104, 195, 169])), decoder.encoding, decoder.fatal, decoder.ignoreBOM);
console.log(
  decoder.decode(new Uint8Array([0xff, 0x41])),
  new TextDecoder("utf-8", { ignoreBOM: false }).decode(new Uint8Array([0xef, 0xbb, 0xbf, 0x41])).length,
);
try {
  new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array([0xff]));
} catch (error) {
  console.log(error.name, error.code, error.message);
}
console.log(btoa("hello"), atob("aGVsbG8="), atob(" aGVs bG8 "));
try {
  btoa("✓");
} catch (error) {
  console.log(error.name, error.message);
}
const streaming = new TextDecoder();
console.log(
  JSON.stringify(streaming.decode(new Uint8Array([0xe2, 0x9c]), { stream: true })),
  streaming.decode(new Uint8Array([0x93])),
);
