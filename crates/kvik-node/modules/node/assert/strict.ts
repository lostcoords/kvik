/** The code of `node:assert/strict`: `assert.strict` of `node:assert`. Its declaration is `types/assert.d.ts`. */

import assert from "node:assert";

const strict = assert.strict;

export const {
  AssertionError,
  ok,
  fail,
  equal,
  notEqual,
  deepEqual,
  notDeepEqual,
  deepStrictEqual,
  notDeepStrictEqual,
  strictEqual,
  notStrictEqual,
  match,
  doesNotMatch,
  throws,
  rejects,
  doesNotThrow,
  doesNotReject,
  ifError,
} = strict;
export { strict };
export default strict;
