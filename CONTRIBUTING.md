# Contributing to Mentalibra

Thanks for wanting to help! Mentalibra is at an early stage; feedback, ideas and testing on real devices are just as valuable as code.

The project language is **English**: code, comments, commit messages, issues, pull requests and documentation.

## Workflow

1. For larger changes, open an issue first and briefly align on the idea.
2. Create a branch from `main` and implement the change with tests.
3. Open a pull request. CI automatically checks formatting, lint, types, tests, mutation tests for changed Rust code, dependencies, and test builds for Windows and Android.

## Code principles

- **Test first:** new core logic comes with tests. `cargo mutants` shows whether the tests really catch bugs.
- **No real family data** in tests, examples or issues. Test data is generated.
- **Logic belongs in the core:** domain rules go into `crates/core` (no I/O, deterministic), not into the UI.
- **Pages only show and ask:** a page (`…Page.svelte`) shows data and calls an interaction (`…Interactors` in Rust). Each outcome of the interaction leads to one page.
- **Think of cheap devices:** use memory and CPU sparingly; the app must be fully usable without AI.
- **Record decisions:** architecture decisions as a short file in `docs/adr/`.

## Before opening a pull request

```sh
pnpm lint && pnpm check && pnpm test
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

## Licensing of contributions

By contributing, you agree that your contribution is published under the [AGPL-3.0-or-later](LICENSE).

## Conduct

Our [Code of Conduct](CODE_OF_CONDUCT.md) applies.
