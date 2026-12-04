# kvik test

`kvik test [--filter <text>] [--fail-fast] [paths...]` runs test files as `deno test` does. A test file has a name
such as `math_test.ts` or `math.test.ts`, and registers its tests with `test` of `kvik:test` and asserts with
`kvik:assert`. The report copies the `pretty` reporter of Deno: one line for each test and step, the `ERRORS` and
`FAILURES` sections with the diff, and the line of the counts.

## Sub-features

- `test-report` prints `running N tests from ./<file>`, a line for each test and step, and the counts.
- `test-failure` shows the failed assertion with its diff, ends with `error: Test failed`, and exit code `1`.
- `test-filter` runs only the tests whose name has the text, and counts the others as filtered out.
- `test-none` ends with `error: No test modules found` and exit code `1` for a folder without test files.

## How to get to it (user POV)

- `kvik test` in a folder with test files, `kvik test <path>`, `kvik test --filter <text> <path>`.

## Driving it with verify-kvik

Preconditions:

- Baseline of the map.

- **Report and failure.**
  ```sh
  W=$($V workdir test)
  mkdir -p "$W/t" "$W/empty"
  cat >"$W/t/math_test.ts" <<'EOF'
  import { test } from "kvik:test";
  import { assertEquals } from "kvik:assert";
  test("adds", () => { assertEquals(1 + 1, 2); });
  test("fails", () => { assertEquals(1 + 1, 3); });
  test("steps", async (t) => { await t.step("inner", () => {}); });
  EOF
  $V drive test --expect-code 1 -- kvik test t
  ```
  stdout starts with `running 3 tests from ./t/math_test.ts`, has `adds ... ok`, `fails ... FAILED`, `  inner ... ok`,
  the diff lines `-   2` and `+   3`, and ends with `FAILED | 2 passed (1 step) | 1 failed`. stderr is
  `error: Test failed`.
- **Filter.** `$V drive test --expect-code 0 -- kvik test --filter adds t`. stdout has `adds ... ok` and
  `ok | 1 passed | 0 failed | 2 filtered out`.
- **No test files.** `$V drive test --expect-code 1 -- kvik test empty`. stderr is `error: No test modules found`.

## Gotchas

- The timings in the report change on each run; compare the lines without them.
- A test file name must match `{*_,*.,}test.{ts,mts,js,mjs}`; `math.ts` is not a test file.
