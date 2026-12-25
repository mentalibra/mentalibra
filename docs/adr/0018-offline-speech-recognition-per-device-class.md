# 0018 – Offline speech recognition per device class

- Status: accepted
- Date: 2026-12-25

## Context

Spike [#6](https://github.com/mentalibra/mentalibra/issues/6) ran
whisper.cpp (CPU only) on ten made-up German sentences. Target: transcribe
faster than spoken (time / audio < 1). Results (details in PR #77 and the
issue):

| Device | Model | Time / audio | Word error rate | Notes |
| --- | --- | --- | --- | --- |
| Dell XPS (Windows) | large-v3-turbo, full 30 s window | 4.6–8.3 | | too slow |
| Dell XPS (Windows) | large-v3-turbo, fitted window, 8 threads | 0.56–0.79 | ~2 % | names can fail ("Mia" → "mir") |
| Motorola Edge 50 Neo | base, full window | 1.1–1.8 | 33–75 % | unusable |
| Motorola Edge 50 Neo | small, fitted window | 0.84–0.94 | ~11 % | times can fail ("halb vier") |
| Xiaomi Mi 8 Lite | – | – | – | pending |

Whisper normally pads every recording to a 30 s window. Fitting the encoder
window to the recording makes short commands fast enough on phones, but made
Whisper repeat sentences; PR #77 adds a margin, single segment, no context
and a filter for repeated sentences.

Voice input in v1 is short commands and notes; the app never depends on it
(typing always works, ADR 0004).

## Decision

- **Engine:** whisper.cpp, built with the shared ggml (ADR 0009), always with
  the fitted window, single segment and the repetition filter.
- **Models by device class** (same self-test idea as ADR 0010):
  | Class | Default |
  | --- | --- |
  | PC | large-v3-turbo |
  | Phone, good | small |
  | Phone, small / minimal | none until measured; base is not offered (error rate too high) |
- **Always show the transcript for confirmation** before it becomes a task or
  event. Dates, times and names are checked by the parser and highlighted, as
  these are the typical errors.
- No dictation on a device without a usable model; the microphone button is
  hidden there. Dictating on one device and transcribing on another is not
  planned for v1 (audio would have to travel through sync).

## Still open

- Mi 8 Lite measurement (small, or a quantized small).
- Confirm the repetition fix with the next spike build.
- Whether a German fine-tuned small model lowers the error rate on phones.
- Newer open models may beat Whisper small on phones and are worth a
  comparison: NVIDIA Parakeet TDT 0.6B v3 (CC-BY-4.0, 25 European
  languages, ONNX exports exist) and Cohere Transcribe 2 Nano (about 450M
  parameters, Apache-2.0, December 2026). Neither runs on whisper.cpp, so
  switching would need another runtime (for example ONNX via tract).

## Consequences

- Voice input on phones is "good enough with confirmation", not hands-free.
- The model download for speech (~490 MB for small) comes on top of the
  language model; setup must explain both and allow skipping.
