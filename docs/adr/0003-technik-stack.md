# 0003 – Rust-Kern, Automerge + iroh, Tauri 2 + Svelte 5

- Status: angenommen
- Datum: 2026-12-10

## Kontext

Eine Codebasis soll auf Android und Windows laufen (später iOS, Linux, macOS), sicher mit Kryptografie umgehen, offline arbeiten und auch auf günstigen, älteren Handys flüssig sein.

## Entscheidung

- **Kern in Rust** (`crates/`): Datenmodell, Regeln, Fairness, Speicher, Abgleich.
- **Automerge** (CRDT) für konfliktfreie Daten, **iroh** für direkte, verschlüsselte Verbindungen zwischen Geräten.
- **Tauri 2** als App-Hülle, Oberfläche mit **Svelte 5 + TypeScript** (klein und schnell).
- Ein **Monorepo** `mentalibra/mentalibra`.

## Folgen

- Tauri auf Android ist jünger als native Apps; Systemnahes (Benachrichtigungen, Hintergrund, Kamera) kommt in eigene Plugins (`plugins/android`).
- Die größten Risiken werden in Meilenstein M0 mit Machbarkeitstests auf echten Geräten geprüft.
