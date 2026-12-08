// TextDecoder encodings other than UTF-8.
console.log(new TextDecoder("utf-16le").decode(new Uint8Array([104, 0, 105, 0])));
console.log(new TextDecoder("latin1").encoding, new TextDecoder("latin1").decode(new Uint8Array([0xe9])));
try {
  new TextDecoder("nope");
} catch (error) {
  console.log(error.name, error.code);
}
