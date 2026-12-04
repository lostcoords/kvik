# kvik test

`kvik test <path>` runs test files as `deno test` does: files named `*_test.ts` register tests with `test` of
`kvik:test` and assert with `kvik:assert`. The report copies the `pretty` reporter of Deno.

## Sub-features

- `test-report` prints a line for each test and step, the failed assertion with its diff, and the counts, and ends
  with code 1 after a failure.
- `test-filter` runs only the tests whose name has the text of `--filter`.

## How to get to it (user POV)

- `kvik test <path>`, `kvik test --filter <text> <path>`.

## Driving it with verify-kvik

Preconditions: none beyond the map.

- **Report and failure.**
  ```sh
  W=$($V workdir test)
  mkdir -p "$W/t"
  cat >"$W/t/math_test.ts" <<'EOF'
  import { test } from "kvik:test";
  import { assertEquals } from "kvik:assert";
  test("adds", () => { assertEquals(1 + 1, 2); });
  test("fails", () => { assertEquals(1 + 1, 3); });
  test("steps", async (t) => { await t.step("inner", () => {}); });
  EOF
  $V drive test --expect-code 1 -- kvik test t
  ```
  stdout starts with `running 3 tests from ./t/math_test.ts` and ends with `FAILED | 2 passed (1 step) | 1 failed`
  and the time; stderr is `error: Test failed`.
- **Filter.** `$V drive test --expect-code 0 -- kvik test --filter adds t`: stdout ends with
  `ok | 1 passed | 0 failed | 2 filtered out` and the time.

## Gotchas

- Test files are named `*_test.ts` or `*.test.ts`; `math.ts` is not one.
