# Node conformance suite

Each case is a script that runs on Node 26 and on kvik. The runner compares the stdout, the stderr, and the exit code
of the two runs, and reports a pass rate for each layer. kvik passes a case when all three are equal.

- `builtins/`: small ES modules that use only built-in modules and globals: `node:fs`, `node:path`, `node:buffer`,
  `node:url`, timers, promise ordering, the output of `console.log`, the codes and messages of errors, `process`,
  and the modules that kvik does not have yet. They protect the engine and the built-ins.
- `packages/cases/`: one smoke script for each npm package, such as commander, chalk, execa, and chokidar. The packages
  are in `packages/package.json` and `packages/package-lock.json`. `packages/node_modules/` is never committed.

## Run

```sh
mise run conformance                          # build kvik, install the packages, run all cases
mise run conformance -- --filter builtins/fs  # only the cases whose name contains the text
mise run conformance -- --expect              # exit 1 when a case of the baseline that passed now fails
```

The task runs `node conformance/run.js` with Node 26.10.0 from mise. To use another kvik, set `KVIK=/path/to/kvik`.
All flags:

| Flag                | Meaning                                                                                     |
| ------------------- | ------------------------------------------------------------------------------------------- |
| `--filter text`     | Run the cases whose name (`builtins/fs-stat`) contains the text. Repeat it for more.         |
| `--expect`          | Exit 1 when a case that passes in `baseline.txt` does not pass. Without it the exit is 0.    |
| `--update-baseline` | Write the results of this run into `baseline.txt` (merged with the cases that did not run).  |
| `--check-node`      | Run each case twice on Node only, and report a case with unstable or failing output.         |
| `--verbose`         | Print the full stdout and stderr of both runtimes for each case that does not pass.          |
| `--timeout seconds` | The limit of one run. The default is 20 s for builtins and 60 s for packages.                |
| `--jobs n`          | The number of cases at once. The default is 4.                                               |
| `--kvik`, `--node`  | The binaries. The default of kvik is `target/debug/kvik`; the default of Node is `node`.     |

The report has one line per case:

```
PASS   builtins/fs-stat
FAIL   builtins/util-basics  exit node=0 kvik=1: Error: No such built-in module: node:util
FAIL   builtins/console-format-number  stdout:1 node="42.5" kvik="42"
BROKEN packages/foo  node: exit 1, wanted 0: ...
```

- `FAIL` shows the first difference: the exit code with the first line of the kvik stderr, else the first differing
  line of the stdout (`stdout:LINE`), else of the stderr.
- `BROKEN` means that Node itself does not run the case as written (it exits with another code, or times out). Fix the
  case; it counts as not passing.
- The summary groups the failures by cause (a missing module, a missing global, a bare package import, ...), then
  prints the pass rate of each layer.

## How a run works

- The runner starts each program in a fresh folder under `target/conformance/<runtime>/<case>/`. That folder is the
  working folder, `HOME`, and `TMPDIR`. The environment is only `PATH`, `HOME`, `TMPDIR`, `LANG`, `TZ=UTC`, and `CI=1`.
  stdin is empty.
- The output is normalized before the comparison: the working folder becomes `<work>`, the repository becomes `<root>`,
  and `(node:123)` becomes `(node:<pid>)`.
- Case files are `.js` ES modules (`conformance/package.json` sets `"type": "module"`), because kvik runs `.js` and
  `.ts` files.

## Add a case

1. Add `builtins/<name>.js` or `packages/cases/<name>.js`. Print what you want to compare with `console.log`. Do not
   print a timestamp, a pid, a random value, an absolute path, or an error stack. Use relative paths: the working folder
   is fresh and empty. Print the `name`, the `code`, and the `message` of an error, not the error.
2. Keep a case about one thing. The comparison stops at the first difference, so a case that checks ten things hides
   nine of them while the first one differs. Print arrays and objects of strings with `JSON.stringify` unless the case
   is about the output of `console.log`.
3. Check it on Node: `mise run conformance -- --check-node --filter <name>` must print `STABLE`.
4. Run it on both and record it: `mise run conformance -- --filter <name> --update-baseline`.

A comment of the first eight lines sets directives for a case that does not end with code 0 or whose stderr differs by
design (an uncaught error):

```js
// conformance: exit=1, ignore-stderr
```

- `exit=N`: the exit code that Node must give. The default is 0.
- `ignore-stderr`: compare the stdout and the exit code only.

A new package goes into `packages/package.json`; run `npm install --ignore-scripts` in `packages/` to update the
lockfile, and commit both files.

## Baseline

`baseline.txt` has one line for each case, `pass name` or `fail name`, and the pass rate of each layer in a comment.
It is the result of the last `--update-baseline` run, so a diff of it shows what a change fixed or broke.

- `--expect` fails a run when a case that is `pass` in the baseline does not pass now. A case that is new or `fail` in
  the baseline never fails the run.
- When a change fixes cases, the report says `improved since the baseline`; record them with `--update-baseline`
  in the same commit.
- Record the baseline with a kvik built from the commit that you describe. A run with `--filter` updates only the
  cases that ran.
