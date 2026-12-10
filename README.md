# Mentalibra

**Private Familien-Organisation, die den Mental Load fair verteilt – lokal, verschlüsselt, ohne Server und ohne Cloud-KI.**

*English: Mentalibra is a private, local-first family organizer that helps households share the mental load fairly. All data stays encrypted on your own devices, devices sync peer-to-peer, and the built-in AI runs locally. Licensed under AGPL-3.0.*

> **Status:** Frühe Entwicklung (Meilenstein M0 – Machbarkeitstests). Noch nicht für den Alltag geeignet.

## Worum es geht

Mentalibra hält gemeinsame Termine, Aufgaben und Zuständigkeiten eines Haushalts zusammen und macht sichtbar, wer was trägt – nicht nur die Arbeit, sondern auch das Daran-Denken. Eine lokale KI hilft als Koordinator: Sie schlägt vor, wer eine Aufgabe übernehmen kann, erinnert und bereitet Entwürfe vor.

Grundsätze:

- **Privat:** Alle Daten liegen nur verschlüsselt auf euren eigenen Geräten. Keine Cloud, kein Konto, keine externe KI.
- **Ohne Server:** Geräte sind gleichberechtigt und gleichen sich direkt ab (Peer-to-Peer). Kein Gerät muss dauerhaft laufen.
- **Für alle Haushalte:** Beliebig viele Mitglieder, private Bereiche und frei definierbare Kreise.
- **Auch auf günstigen Handys:** Die Verwaltung läuft immer, auch ohne KI; die KI-Stufen richten sich nach dem Gerät.
- **Ruhig:** Entlasten statt ablenken – keine Punktestände, keine Badges.

## Technik

| Baustein | Technik |
| --- | --- |
| Kern | Rust (`crates/`) |
| Datenabgleich | [Automerge](https://automerge.org) (CRDT) + [iroh](https://iroh.computer) (P2P) |
| App | [Tauri 2](https://tauri.app) + [Svelte 5](https://svelte.dev) + TypeScript (`apps/mentalibra`) |
| Lokale KI | llama.cpp, whisper.cpp (austauschbar) |
| Plattformen | Android und Windows (iOS, Linux, macOS später) |

## Repo-Aufbau

```text
crates/
  core/        Datenmodell, Regel-Engine, Fairness
  store/       Verschlüsselung, Schlüssel, Speicher
  sync/        iroh + Automerge, Kopplung
  dav/         CalDAV, CardDAV (später IMAP)
  ai/          Anbindung für Sprachmodell und Spracherkennung
apps/
  mentalibra/  Tauri-App für Android und Windows
plugins/
  android/     systemnahe Android-Funktionen
catalog/       offener Aufgabenkatalog als Daten
docs/
  adr/         Architektur-Entscheidungen
```

## Entwickeln

Voraussetzungen: [Rust](https://rustup.rs) (stable), Node.js 22, pnpm 10 und die [Tauri-Voraussetzungen](https://tauri.app/start/prerequisites/) für dein System. Für Android zusätzlich Android Studio mit SDK und NDK.

```sh
pnpm install
pnpm dev                    # Desktop-App mit Live-Reload
pnpm tauri android dev      # auf einem angeschlossenen Android-Gerät

pnpm lint && pnpm check && pnpm test      # Frontend prüfen
cargo clippy --workspace --all-targets    # Rust prüfen
cargo test --workspace
cargo mutants                             # Mutation-Tests für den Kern
```

Mehr dazu in [CONTRIBUTING.md](CONTRIBUTING.md).

## Releases

- **Nightly:** täglicher Vorab-Build aus `main` unter [Releases → nightly](https://github.com/mentalibra/mentalibra/releases/tag/nightly).
- **Stable:** signierte Versionen mit Windows-Installer und Android-APK unter [Releases](https://github.com/mentalibra/mentalibra/releases). Android-Updates ohne Play Store z. B. mit [Obtainium](https://obtainium.imranr.dev).

## Lizenz

[GNU Affero General Public License v3.0 oder später](LICENSE). Mentalibra ist und bleibt freie Software und wird über Spenden getragen.
