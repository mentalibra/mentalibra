# Hinweise für KI-Assistenten

- Sprache im Projekt: Deutsch (Code-Bezeichner Englisch).
- Test zuerst; Kern-Logik in `crates/core` muss `cargo mutants` ohne übersehene Mutanten bestehen.
- Vor jedem Commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm lint && pnpm check && pnpm test`.
- Keine echten Familiendaten in Tests oder Beispielen.
- Architektur-Entscheidungen stehen in `docs/adr/`; neue Entscheidungen dort als ADR festhalten.
- `apps/mentalibra/src-tauri/gen/android` ist generiert, aber eingecheckt (Signier-Konfiguration in `app/build.gradle.kts`).
