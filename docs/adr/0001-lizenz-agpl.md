# 0001 – Lizenz AGPL-3.0-or-later

- Status: angenommen
- Datum: 2026-12-09

## Kontext

Mentalibra soll dauerhaft freie Software bleiben, über Spenden getragen werden und gemeinschaftlich wachsen. Abwandlungen, die als Dienst angeboten werden (z. B. ein späterer optionaler Server-Peer), sollen ebenfalls offen bleiben.

## Entscheidung

Der gesamte Code steht unter der GNU Affero General Public License v3.0 oder später (`AGPL-3.0-or-later`). Abhängigkeiten müssen mit dieser Lizenz vereinbar sein; `cargo deny` prüft das in der CI.

## Folgen

- Wer Mentalibra verändert und anbietet, auch über ein Netzwerk, muss den Quellcode offenlegen.
- Einige proprietäre Bibliotheken scheiden aus.
