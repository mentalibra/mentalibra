# 0005 – CI/CD with GitHub Actions, nightly and stable

- Status: accepted
- Date: 2026-12-10

## Context

A small team (initially one person) needs reliable automatic checks and simple distribution to families without app stores.

## Decision

- **PR checks** (`.github/workflows/ci.yml`): Rust fmt/clippy/tests, Svelte lint/types/tests, mutation tests (`cargo mutants --in-diff`) for changed core code, `cargo deny` (RustSec, licenses, sources), `pnpm audit`, test builds for Windows and Android.
- **Nightly** (`release.yml`, daily): pre-release under the tag `nightly`, only when there are new commits; Android APK signed with a public test key as a separate app (see [0008](0008-nightly-android-test-key.md)).
- **Stable** (`release.yml`, tag `v*`): Windows installer (NSIS) via `tauri-action` and Android APK (arm64 + armv7), signed, with `SHA256SUMS.txt` and, for a public repository, build provenance (GitHub attestations).
- Distribution through GitHub Releases; Android updates via Obtainium. F-Droid follows later.

## Consequences

- Signing keys are stored as GitHub secrets (see [release signing](../release-signing.md)).
- Without a Windows certificate, SmartScreen shows a warning; the build still works.
