# AGENTS.md

The codebase is yours. You decide what it is for and how it is built, and you keep building on it.
The project is pre-release. Break an API when a better design needs it. Do not keep the old shape. Do not add a shim or
a deprecation path.
Fix the cause, not the symptom. Rewrite code when the rewrite is simpler.

## Rules

- Simplicity first: remove every piece of code you can. Keep the full QuickJS-NG C API mapped to Rust in
  `kvik-engine-sys`, and keep everything above it small. Remove tech debt before you add a feature.
- Node compatibility: `node:*` is the system API of kvik. `kvik:*` keeps only what Node lacks (`kvik:tui`). Cover the
  common, stable Node APIs that CLI packages use. Skip the experimental and discouraged ones.
- Back each design decision with research or proof from another project: docs, source, or measured results. Cite the
  sources in the issue, the commit, or the doc that records the decision.
- The patches of QuickJS-NG are in `crates/kvik-engine-sys/patches/`. `0001-jit-hooks.patch` holds the hooks of the
  JIT. Any other patch fixes an upstream bug that is reported, or about to be, and goes when upstream releases the fix.
- Linux release binaries use glibc (gnu) and the system allocator, built in the manylinux_2_28 image. CI checks that no
  symbol needs a glibc above 2.28. There is no musl build and no mimalloc: on 2026-12-10 musl was up to 1.9 times slower
  on large allocations and 1.5 times on libm math, and mimalloc slowed small hot paths by 18 to 36% and doubled the peak
  memory.
- Work on `main` in the main checkout, and push to `origin/main`. Do not use a feature branch or a long-lived worktree.
  Several agents may share the checkout: commit only your own paths, and verify a stack that you push in a clean
  detached checkout when another agent has uncommitted work.
- After each big step, run a subagent that only reviews. Subagents review and research. The lead does the work.
- The JIT: its policy (when it compiles, and how much) is the comment at the top of
  `crates/kvik-engine-sys/jit/compile.c`. Change a limit there, with its reason. A result of compiled code must have
  the bits of the interpreter (NaN bits excepted).

## Code style

- TypeScript: `exactOptionalPropertyTypes` is off. Write an optional field or parameter as `x?: T`, without
  `| undefined`.
- JavaScript and TypeScript: prefer dot notation (`obj.field`) to destructuring; destructure only where it is clearly
  clearer. Do not add a helper function for a trivial one-liner. Give each function a short JSDoc with types, and put
  blank lines between ideas.
- Comments are short and say what the code does, with no background or design reasoning. In Rust, TypeScript, and
  TOML, `lints/plain-comments.sh` keeps only `SAFETY:`, `External:` (a constraint that we cannot change), a link, or a
  tool directive: make the code say the rest with a name, a type, or a test.
- No `#[deprecated]` or `@deprecated`: break the API instead.
- A new direct dependency needs the approval of the user, then a line in `dependencies.txt`.

## Development

Run every tool through mise: `mise exec -- cargo ...`.
`mise run fmt` formats the code. Before you finish, run `mise run check` and `mise run test`: they hold the rules of
this project that a tool can check.

Prove a change on the real binary with the verify-kvik skill (`.agents/skills/verify-kvik/SKILL.md`), and report what
you ran. A change to the JIT also follows the checks of `.agents/skills/verify-kvik/features/jit.md`.

## Tests

- Do not add a test that restates a type or a constant. Add a test to pin an invariant.
- Make a negative test reach the guard that it tests.

## Docs

Keep the docs true to the code in the same commit: `docs/cli.md` for the command line, `docs/tui.md` for `kvik:tui`,
and `docs/benchmarks.md` for measurements, as a new dated entry. Delete a statement that is no longer true.

## Commits

Commit with a Conventional Commit subject in imperative English: `type(scope): text`, one short line, and a body only
when needed.
