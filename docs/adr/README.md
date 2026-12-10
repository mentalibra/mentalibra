# Architektur-Entscheidungen (ADR)

Jede wichtige Entscheidung steht in einer eigenen, kurzen Datei: Kontext, Entscheidung, Folgen. Neue ADRs bekommen die nächste freie Nummer und starten mit der Vorlage [`0000-vorlage.md`](0000-vorlage.md). Eine überholte Entscheidung wird nicht gelöscht, sondern als „ersetzt durch …“ markiert.

| Nr. | Entscheidung | Status |
| --- | --- | --- |
| [0001](0001-lizenz-agpl.md) | Lizenz AGPL-3.0-or-later | angenommen |
| [0002](0002-lokal-und-ohne-server.md) | Lokal, verschlüsselt, gleichberechtigte Geräte ohne Server | angenommen |
| [0003](0003-technik-stack.md) | Rust-Kern, Automerge + iroh, Tauri 2 + Svelte 5 | angenommen |
| [0004](0004-lokale-ki-als-koordinator.md) | Lokale KI als Koordinator, Verwaltung immer ohne KI | angenommen |
| [0005](0005-ci-und-releases.md) | CI/CD mit GitHub Actions, Nightly und Stable | angenommen |
