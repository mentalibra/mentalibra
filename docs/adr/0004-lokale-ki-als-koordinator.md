# 0004 – Lokale KI als Koordinator, Verwaltung immer ohne KI

- Status: angenommen
- Datum: 2026-12-10

## Kontext

Die KI soll im Haushalt wie eine weitere koordinierende Person wirken. Externe KI-Dienste sind wegen der sensiblen Daten ausgeschlossen. Geräte unterscheiden sich stark in Leistung.

## Entscheidung

- Nur lokale Modelle (llama.cpp, whisper.cpp), austauschbar angebunden (`crates/ai`).
- Standard: ein kleines Modell (1–4 Mrd. Parameter, je nach Gerät) auf jedem Gerät; stärkere Geräte können zusätzlich ein größeres Modell nutzen.
- Umsetzungsreihenfolge: (1) jedes Gerät hat eine kleine KI, (2) nur ein Gerät hat KI und übernimmt die KI-Jobs der anderen, (3) später ganz ohne KI, dann übernehmen Personen die Koordinator-Aufgaben.
- Kalender, Aufgaben und Erinnerungen funktionieren immer ohne KI.

## Folgen

- Geräte mit 2 GB RAM nehmen ohne eigene KI teil.
- Modelle werden nachgeladen, nicht mit der App ausgeliefert.
