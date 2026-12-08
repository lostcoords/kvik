// TextEncoder.encodeInto fills a buffer and reports the progress.
const encoder = new TextEncoder();
console.log(encoder.encodeInto("abc", new Uint8Array(2)), encoder.encodeInto("😀", new Uint8Array(3)));
const target = new Uint8Array(6);
console.log(encoder.encodeInto("héé", target), target);
