# Notes for AI assistants

- Project language is English: identifiers, comments, commit messages, docs, issues and pull requests (ADR 0006). UI texts live in `apps/mentalibra/src/lib/i18n.ts` (English source, German translation).
- Follow `docs/coding-guidelines.md` (naming: a class is named after its responsibility, a process as a behavior noun or a thing as its noun, methods never repeat the class name, common words only; role suffixes …Page/…Interactors/…Rules/…Codec/…Mapper/…Store/…Provider; ADR 0014). Check new names against it in flow design and review.
- Test first; core logic in `crates/core` must pass `cargo mutants` with no missed mutants.
- Before every commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm lint && pnpm check && pnpm test`.
- No real family data in tests or examples.
- Architecture decisions live in `docs/adr/`; record new decisions there as an ADR.
- `apps/mentalibra/src-tauri/gen/android` is generated but committed (signing config in `app/build.gradle.kts`).
