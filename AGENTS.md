# Notes for AI assistants

- Project language is English: identifiers, comments, commit messages, docs, issues and pull requests (ADR 0006). UI texts live in `apps/mentalibra/src/lib/i18n.ts` (English source, German translation).
- Follow `docs/coding-guidelines.md` (naming: a class is named after its responsibility, a process as a behavior noun or a thing as its noun, methods never repeat the class name, common words only; role suffixes …Page/…Interactors/…Rules/…Codec/…Mapper/…Store/…Provider; ADR 0014). Check new names against it in flow design and review.
- Test first; core logic in `crates/core` must pass `cargo mutants` with no missed mutants.
- Before every commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm lint && pnpm check && pnpm test`.
- No real family data in tests or examples.
- Architecture decisions live in `docs/adr/`; record new decisions there as an ADR.
- `apps/mentalibra/src-tauri/gen/android` is generated but committed (signing config in `app/build.gradle.kts`).

## Deviations from the plan

You may deviate from the plan or the flow design on your own when there is a good reason. Every deviation must be visible, approved before the pull request, and possible to undo.

- A deviation is anything built differently or in addition: structure (class, file, interface, configuration), behavior, a new domain rule, or a skipped mandatory step. This includes class and method names that the coding guidelines take over from the flow design.
- Give each deviation its own commit, so it can be reverted alone. If a revert is not enough (keys, file formats, stored data), say so.
- When the work is built, report every deviation: what, why, consequences, way back. Write "none" if there are none.
- **With deviations, do not push and do not open a pull request** until the maintainer has approved them. A short yes is enough. If another one comes up later, ask again before merging.
- No assistant approves deviations, neither its own nor those of another assistant.
- List approved deviations in the pull request under "Deviations from the design".

## Reviewing the work of another assistant

- Report findings, do not change the code.
- For each new or changed method, compare the role of its class (suffix) with what the method does, using the table in the coding guidelines. Green tests say nothing about structure.
- Compare the code with the flow design first and read the list of deviations afterwards. A difference missing from the list is a finding.
- For keys, sync and data from other devices, ask what a removed or hostile device could do. At least one test must play that device.
