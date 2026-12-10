# kvik test

`kvik test [flags] [patterns...]` runs `node:test` files as `node --test` does: each file in its own `kvik <file>`, with
the `spec` reporter of Node and its summary. A test file also runs alone with `kvik <file>`.

## Sub-features

- `test-report` prints a line for each test, `▶` for a suite, the summary, and the failing tests with their place and
  error, and ends with code 1 after a failure.
- `test-filter` runs only the tests whose name matches `--test-name-pattern`.
- `test-alone` runs one test file with `kvik <file>`, which prints the same report.

## How to get to it (user POV)

- `kvik test`, `kvik test --test-name-pattern adds`, `kvik t/math.test.ts`.

## Driving it with verify-kvik

Preconditions: none beyond the map.

- **Report and failure.**
  ```sh
  W=$($V workdir test)
  mkdir -p "$W/t"
  cat >"$W/t/math.test.ts" <<'EOF'
  import { test, describe, it } from "node:test";
  import assert from "node:assert";
  test("adds", () => { assert.strictEqual(1 + 1, 2); });
  test("fails", () => { assert.strictEqual(1 + 1, 3); });
  describe("suite", () => { it("inner", () => {}); });
  EOF
  $V drive test --expect-code 1 -- kvik test
  ```
  stdout has `✔ adds`, `✖ fails`, `▶ suite`, `  ✔ inner`, then `ℹ tests 3`, `ℹ suites 1`, `ℹ pass 2`, `ℹ fail 1`,
  and the failing test `test at t/math.test.ts:4:1` with `AssertionError [ERR_ASSERTION]`.
- **Filter.** `$V drive test --expect-code 0 -- kvik test --test-name-pattern adds`: stdout has `✔ adds` only, and
  `ℹ pass 1`.
- **Alone.** `$V drive test --expect-code 1 -- kvik t/math.test.ts`: the same report for the file.

## Gotchas

- Durations, such as `(0.42ms)`, change from run to run.
