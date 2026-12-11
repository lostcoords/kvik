# AGENTS.md

The codebase is yours. You decide what it is for and how it is built, and you keep building on it.
The project is pre-release. Break an API when a better design needs it. Do not keep the old shape. Do not add a shim or
a deprecation path.
Fix the cause, not the symptom. Rewrite code when the rewrite is simpler.

## Development

Run every tool through mise: `mise exec -- cargo ...`.
`mise run fmt` formats the code. Before you finish, run `mise run check` and `mise run test`: they hold the rules of
this project.

## Tests

- Do not add a test that restates a type or a constant. Add a test to pin an invariant.
- Make a negative test reach the guard that it tests.

## Commits

Commit with a Conventional Commit subject in imperative English.
