// Read and write numbers in buffers.
import { Buffer } from "node:buffer";

const buffer = Buffer.alloc(16);
buffer.writeUInt8(255, 0);
buffer.writeInt8(-2, 1);
buffer.writeUInt16BE(0x12_34, 2);
buffer.writeUInt16LE(0x12_34, 4);
buffer.writeInt32BE(-123_456, 6);
buffer.writeUInt32LE(0xde_ad_be_ef, 10);
console.log(buffer);
console.log(
  buffer.readUInt8(0),
  buffer.readInt8(1),
  buffer.readUInt16BE(2),
  buffer.readUInt16LE(4),
  buffer.readInt32BE(6),
  buffer.readUInt32LE(10),
);
const wide = Buffer.alloc(16);
wide.writeDoubleBE(Math.PI, 0);
wide.writeFloatLE(1.5, 8);
wide.writeBigInt64LE(-5n, 8);
console.log(wide.readDoubleBE(0), wide.readBigInt64LE(8), wide.readBigUInt64BE(8));
console.log(buffer.readUIntBE(2, 3), buffer.readIntLE(2, 6));
for (const run of [
  () => buffer.readUInt8(16),
  () => buffer.writeUInt8(256, 0),
  () => buffer.readUInt16LE(15),
  () => buffer.writeUInt8(1, -1),
]) {
  try {
    run();
  } catch (error) {
    console.log(error.name, error.code, error.message);
  }
}
