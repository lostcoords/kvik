// nanoid: ids with their size and alphabet.
import { customAlphabet, nanoid } from "nanoid";

console.log(
  nanoid().length,
  nanoid(10).length,
  /^[A-Za-z0-9_-]+$/.test(nanoid()),
  customAlphabet("ab", 12)().replace(/[ab]/g, "") === "",
);
