# 0010 – Default language model per device class

- Status: proposed
- Date: 2026-12-12

## Context

ADR 0003/0004: every device is an equal peer with its own small model;
stronger devices may run a larger one; AI jobs go to a suitable reachable
device. The app must stay fully usable without AI and on cheap phones
(goal: Android 8, 2 GB RAM).

Spike [#5](https://github.com/mentalibra/mentalibra/issues/5) measured
llama.cpp on the CPU (no GPU yet) with Qwen3.5 in Q4_K_M. Target from the
spike page: a reminder text of about 60 tokens within 10 s, so
**≥ 6 tokens/s generation**.

| Device | Model | Prompt (t/s) | Generation (t/s) | RAM | Notes |
| --- | --- | --- | --- | --- | --- |
| Dell XPS (Windows, CPU only) | 2B | 66 | 21 | 1.86 GB | |
| Dell XPS (Windows, CPU only) | 4B | | 9.4 | 4.1 GB | |
| Motorola Edge 50 Neo | 2B | | 9.1 | 1.6 GB | 5 min / 31 runs, stable |
| Motorola Edge 50 Neo | 4B | | 4.0 | 3.1 GB | below target |
| Xiaomi Mi 8 Lite (4 GB, Android 10) | 2B | – | – | – | not measured yet (model download failed) |

## Proposed decision

Choose the model per device by measuring, not only by RAM:

| Class | Typical device | Default model | Optional |
| --- | --- | --- | --- |
| PC | laptop/desktop, ≥ 8 GB RAM | Qwen3.5 4B (9.4 t/s CPU) | 2B for quick jobs; larger with GPU later |
| Phone, good | ≥ 6 GB RAM and 2B ≥ 6 t/s | Qwen3.5 2B | 4B not offered (4.0 t/s) |
| Phone, small | 4 GB RAM, or 2B < 6 t/s | a sub-1B model (Qwen3.5 0.8B, to be measured) or no model | – |
| Phone, minimal | ≤ 3 GB RAM | no model: device creates jobs, others run them | – |

- At setup, and on request, the app runs a short self-test (a fixed prompt,
  a few seconds) and proposes the class. The person can override it.
- Models are downloaded after setup, never bundled in the APK.
- Jobs that need a larger model than the device has are left in the job list
  for a stronger peer (ADR 0003). Private jobs only run on the person's own
  devices; if none of them can, they wait or are done by the person.
- The 4B model on the PC is the default for drafts (e-mails, summaries).

## Open before acceptance

- Measure the Mi 8 Lite with 2B and with Qwen3.5 0.8B (download problem:
  Hugging Face rate limit/DNS; see the download retry fix).
- Whether 0.8B gives usable German output for our prompts, or whether the
  small class should run no model at all.
- Battery cost per job on the Motorola (only stability was measured).
- GPU (Vulkan) on the PC; this may make 7–8B usable there later.

## Consequences

- Prompts and job types must be designed so the 2B model can do the common
  ones (reminder texts, classifying, short summaries).
- The capability a device announces in the household document includes its
  model class, so job assignment can respect it.
