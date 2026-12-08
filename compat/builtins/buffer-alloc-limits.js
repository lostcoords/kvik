// The size limits of Buffer.alloc.
import { Buffer, constants } from "node:buffer";

console.log(constants.MAX_LENGTH > 2 ** 31, typeof constants.MAX_STRING_LENGTH);
for (const size of [-1, 2 ** 53, NaN]) {
  try {
    Buffer.alloc(size);
  } catch (error) {
    console.log(error.name, error.code, error.message);
  }
}
