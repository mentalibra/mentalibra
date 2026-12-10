# 0002 – Lokal, verschlüsselt, gleichberechtigte Geräte ohne Server

- Status: angenommen
- Datum: 2026-12-10

## Kontext

Familiendaten (Gesundheit, Behörden, Befinden, Beziehungen) sind hochsensibel. Gleichzeitig sollen Handys und Rechner eines Haushalts ständig abgeglichen sein.

## Entscheidung

- Daten liegen ausschließlich verschlüsselt auf den Geräten der Haushaltsmitglieder; es gibt keine Klardaten auf Datenträgern.
- Alle Geräte sind gleichberechtigt. Kein Gerät hat eine Haupt- oder Serverrolle; jedes kann allein weiterarbeiten.
- Arbeit (z. B. KI-Jobs, Mail- und Kalenderabgleich) übernimmt das jeweils passende, gerade wache Gerät, mit Ablaufzeit und Rückfall auf das eigene Gerät. Private Jobs laufen nur auf den Geräten der jeweiligen Person.
- Ein dedizierter Server (eigener Rechner oder vServer) ist ab v2 als **optionaler** zusätzlicher Peer denkbar, nie als Voraussetzung.

## Folgen

- Abgleich nur, wenn mindestens zwei Geräte gleichzeitig erreichbar sind.
- Echtzeit-Wecken auf Android braucht einen Push-Verteiler (UnifiedPush/ntfy) mit inhaltslosem Signal.
