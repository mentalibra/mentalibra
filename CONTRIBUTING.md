# Mitmachen bei Mentalibra

Schön, dass du helfen willst! Mentalibra ist in einer frühen Phase; Rückmeldungen, Ideen und Tests auf echten Geräten sind genauso wertvoll wie Code.

## Ablauf

1. Für größere Änderungen zuerst ein Issue öffnen und die Idee kurz abstimmen.
2. Branch von `main` anlegen, Änderung mit Tests umsetzen.
3. Pull Request öffnen. Die CI prüft automatisch Formatierung, Lint, Typen, Tests, Mutation-Tests für geänderten Rust-Code, Abhängigkeiten und Probe-Builds für Windows und Android.

## Grundsätze für Code

- **Test zuerst:** Neue Logik im Kern kommt mit Tests. `cargo mutants` zeigt, ob die Tests Fehler wirklich bemerken.
- **Keine echten Familiendaten** in Tests, Beispielen oder Issues. Testdaten werden erzeugt.
- **Logik in den Kern:** Fachliche Regeln gehören in `crates/core` (ohne Ein-/Ausgabe, deterministisch), nicht in die Oberfläche.
- **Günstige Geräte mitdenken:** Speicher und Rechenzeit sparsam einsetzen; die App muss ohne KI vollständig nutzbar sein.
- **Entscheidungen festhalten:** Architektur-Entscheidungen als kurze Datei in `docs/adr/`.

## Prüfen vor dem Pull Request

```sh
pnpm lint && pnpm check && pnpm test
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

## Lizenz der Beiträge

Mit einem Beitrag stimmst du zu, dass er unter der [AGPL-3.0-or-later](LICENSE) veröffentlicht wird.

## Verhalten

Es gilt unser [Verhaltenskodex](CODE_OF_CONDUCT.md).
