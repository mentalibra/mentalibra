# 0005 – CI/CD mit GitHub Actions, Nightly und Stable

- Status: angenommen
- Datum: 2026-12-10

## Kontext

Ein kleines Team (anfangs eine Person) braucht verlässliche, automatische Prüfungen und einfache Verteilung an Familien ohne App-Stores.

## Entscheidung

- **PR-Checks** (`.github/workflows/ci.yml`): Rust fmt/clippy/Tests, Svelte Lint/Typen/Tests, Mutation-Tests (`cargo mutants --in-diff`) für geänderten Kern-Code, `cargo deny` (RustSec, Lizenzen, Quellen), `pnpm audit`, Probe-Builds für Windows und Android.
- **Nightly** (`release.yml`, täglich): Vorabversion unter dem Tag `nightly`, nur wenn es neue Commits gibt.
- **Stable** (`release.yml`, Tag `v*`): Windows-Installer (NSIS) via `tauri-action` und Android-APK (arm64 + armv7), signiert, mit `SHA256SUMS.txt` und – bei öffentlichem Repo – Build-Provenienz (GitHub Attestations).
- Verteilung über GitHub Releases; Android-Updates mit Obtainium. F-Droid folgt später.

## Folgen

- Signierschlüssel liegen als GitHub-Secrets vor (siehe [Release-Signierung](../release-signierung.md)).
- Ohne Windows-Zertifikat zeigt SmartScreen eine Warnung; der Build funktioniert trotzdem.
