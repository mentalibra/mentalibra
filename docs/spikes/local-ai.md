# Spikes #5 and #6 – Local language model and German speech recognition

Issues: [#5](https://github.com/mentalibra/mentalibra/issues/5) (llama.cpp),
[#6](https://github.com/mentalibra/mentalibra/issues/6) (whisper.cpp)

## What was built

- `crates/ai` (pure Rust, mutation-tested): word error rate for German
  (`wer`), throughput and real-time factor (`throughput`) and ten made-up
  German test sentences (`sentences`).
- App: page **AI test** (link on the start screen).
  - Downloads models into the app data folder (presets below, or any https
    URL). Nothing typed or spoken leaves the device.
  - Language model: runs a prompt with greedy sampling and shows load time,
    prompt and generation speed in tokens per second, memory use, and with
    "Repeat for 5 minutes" the battery drop.
  - Speech recognition: read the ten sentences aloud one by one; each
    recording is resampled to 16 kHz mono and transcribed in German. The page
    shows the transcript, the word error rate, the processing time relative
    to the audio length and the average word error rate.
- Bindings: [`llama-cpp-2`](https://github.com/utilityai/llama-cpp-rs)
  (MIT/Apache-2.0) and [`whisper-rs`](https://codeberg.org/tazz4843/whisper-rs)
  (Unlicense, now allowed in `deny.toml`). Both build llama.cpp/whisper.cpp
  from source with CMake; no proprietary parts.

## Finding: llama.cpp and whisper.cpp cannot share one binary (yet)

Both binding crates compile their own copy of ggml. Linking both fails with
hundreds of duplicate symbols (`gguf_init_empty`, `gguf_free`, …). For the
spikes each engine therefore sits behind its own Cargo feature, `spike-llm`
and `spike-stt`, and gets its own test build (workflow **Spike builds**).

Options for the real app, to decide in #8:

1. Build llama.cpp and whisper.cpp ourselves against **one** shared ggml
   (`llama-cpp-sys-2` has `system-ggml`; whisper-rs-sys would need a patch).
2. Load one engine as a separate dynamic library or process.
3. Pure Rust engines (for example candle) for one or both, at some speed cost.

## Model presets

| Purpose | Model | Size | License |
| --- | --- | --- | --- |
| Language, small | Qwen3.5 2B, Q4_K_M (unsloth GGUF) | ~1.3 GB | Apache-2.0 |
| Language, medium | Qwen3.5 4B, Q4_K_M (unsloth GGUF) | ~2.7 GB | Apache-2.0 |
| Speech, phone | Whisper base | ~150 MB | MIT |
| Speech, phone/PC | Whisper small | ~490 MB | MIT |
| Speech, PC | Whisper large-v3-turbo, q5_0 | ~580 MB | MIT |

The Qwen file names follow unsloth's naming scheme and could not be checked
from the build environment (Hugging Face is not reachable there). If a
download fails, paste the right URL into "Other model".

## Not covered yet

- No GPU: the builds use the CPU only (also on the Dell's RTX 3050). A
  Vulkan build is a follow-up once CPU numbers exist.
- Battery drain comes from the WebView's Battery Status API; if a phone does
  not offer it, read the battery percentage before and after by hand.
- The microphone needs the Android permission `RECORD_AUDIO`, now in the
  manifest. If recording fails on a phone, note it in the results.

## Measure on real devices

1. Get the builds from the pull request's **Spike builds** run:
   `mentalibra-android-spike-llm`, `mentalibra-android-spike-stt` and the
   Windows equivalents. Install one, test, then install the other.
2. Language model: download both Qwen presets. For each, run the default
   prompt three times, then once with "Repeat for 5 minutes" (phone at
   least 50 % charged, not plugged in).
3. Speech: download Whisper base and small on phones, large-v3-turbo on the
   PC. Read all ten sentences per model in a quiet room.

### Results: language model (#5)

| Device | Model | Load (ms) | Prompt (t/s) | Generation (t/s) | RAM (MB) | Battery / 5 min |
| --- | --- | --- | --- | --- | --- | --- |
| Phone 1 (Motorola Edge 50 Neo) | 2B | 1000 | 19.5 | 9.1 | 1636 | repeat with the screen on | 31 runs in 5 min at 8.9 t/s |
| Phone 1 (Motorola Edge 50 Neo) | 4B | 1138 | 7.7 | 4.0 | 3060 | |
| Phone 2 | 2B | | | | | |
| Phone 2 | 4B | | | | | |
| Low-end test phone | 2B | | | | | |
| Dell XPS | 2B | 1067 | 66.2 | 21.0 | 1861 | – |
| Dell XPS | 4B | 2265 | 20.5 | 9.4 | 4106 | – |

Measured on 2026-12-12, CPU only, 23 prompt tokens, third run of each.
The low-end test phone could not download a model yet (see below).

Findings from the test, fixed in the spike page:

- After pressing a download button nothing showed for several seconds; the
  page now shows the download at once.
- Hugging Face answered `HTTP 429` after about 7 GB from one home address,
  and a network switch broke a download. Downloads now resume the `.part`
  file with a `Range` request and retry up to 8 times (server's
  `Retry-After`, else 2 s, 4 s, 8 s …, at most 5 min). The real app needs
  the same, and maybe a mirror.
- The model list kept the old model after a new download, so a "4B" run
  measured 2B. The page now selects the model that was just downloaded.
- The WebView's battery value did not change during 5 minutes of load
  (the phone was at 100 %). A repeat read by hand (78 % → 72 %) is not
  valid: the screen went off, the app was throttled to 0.3 t/s and only 11
  runs finished in 7.5 minutes. Repeat with the screen kept on.
- Finding for the job design (#8): with the screen off, Android throttles
  the app so much that local model work almost stops. AI jobs on a phone
  need the app in the foreground or a foreground service, otherwise they
  belong on another device.

### Results: speech recognition (#6)

| Device | Model | Avg. word error rate | Time / audio | Load (ms) | RAM (MB) |
| --- | --- | --- | --- | --- | --- |
| Phone 1 (Motorola Edge 50 Neo) | base, full window | 33–75 % (4 sentences) | 1.10–1.79 | ~170 | ~660 |
| Phone 1 (Motorola Edge 50 Neo) | small, fitted window | 0–25 % (4 sentences, ≈ 11 %) | 0.84–0.94 | ~430 | ~960 |
| Low-end test phone | base | | | | |
| Dell XPS | large-v3-turbo, full window | 6 % (≈ 1 % with number words counted as digits) | 4.6–8.3 | 500–1150 | ~1003 |
| Dell XPS | large-v3-turbo, fitted window, 8 threads | ≈ 2 % without repetitions | 0.56–0.79 | ~500 | ~710 |

Measured on 2026-12-18/19, one speaker in a quiet room.

- **Full window:** Whisper always encodes 30 s of audio, so a 4 s sentence
  took 5–8× its length on the Dell. Fitting the encoder context to the
  sentence (`audio_ctx`) and using 8 threads made it 10× faster.
- **Repetitions:** with the fitted window (64-frame margin) Whisper repeated
  4 of 10 sentences on the Dell, one of them nine times. The spike now uses a
  128-frame margin, one segment per recording, no carried-over context, and
  drops a sentence that repeats the one before it. To be checked with the
  next spike build.
- **Spelling:** Whisper writes numbers as digits ("12. März", "9 Uhr") and
  some compounds with a hyphen. The word error rate now counts these as
  correct.
- **Real errors:** names ("Mia" → "mir") and "halb vier" → "Het 4" with
  small on the phone. Names from the household can be passed to Whisper as
  an initial prompt later.
- Phone 1 small is just faster than real time; good enough for dictating
  a short note, but noticeably less accurate than large-v3-turbo on the PC.

### Comparison with newer open models (#143)

Same CPU, same audio: 40 German sentences from the FLEURS test set
(CC-BY-4.0, read speech, about 15 s each, 587 s in total), cloud x86, 4
threads, no GPU, measured 2026-12-25. Word error rate after lowercasing and
removing punctuation. Time / audio excludes loading the model.

| Model | Runtime | Size on disk | Word error rate | Time / audio | License |
| --- | --- | --- | --- | --- | --- |
| Whisper small | whisper.cpp | 488 MB (f16) | 10.5 % | 0.30 | MIT |
| Whisper small, fitted window | whisper.cpp | 488 MB | 10.3 % | 0.22 | MIT |
| Parakeet TDT 0.6B v3, int8 | ONNX Runtime (onnx-asr) | 630 MB | 5.2 % | 0.04 | CC-BY-4.0 |
| Parakeet TDT 0.6B v3, fp32 | ONNX Runtime | 2.5 GB | 5.1 % | 0.08 | CC-BY-4.0 |
| Cohere Transcribe 2 Nano | PyTorch (Transformers), fp32 | 870 MB (bf16) | 3.5 % | 0.08 | Apache-2.0 |
| Moonshine Streaming Small DE (~123M) | PyTorch (Transformers), fp32 | 431 MB (fp32; ~122 MB int8) | 5.8 % | 0.07 | MIT |
| Moonshine Streaming Tiny DE (27M) | PyTorch (Transformers), fp32 | 104 MB (fp32; ~32 MB int8) | 9.7 % | 0.03 | MIT |

- The small German-only Moonshine models are the surprise: Small DE nearly
  matches Parakeet at a fifth of its size, and Tiny DE (27M parameters)
  beats Whisper small at about 1/15 of its size. Moonshine publishes
  quantized ONNX builds (int8 costs about 1 point of error rate according
  to its model card) and is built for streaming on small devices.
- Parakeet and Cohere Nano make half or a third of Whisper small's errors and run
  3–8× faster on the same CPU. Whisper small's 10.5 % matches what the
  Motorola showed (≈ 11 %).
- **Caveats:** FLEURS is read news-style text, not short household
  commands; a cloud CPU is not a phone; FLEURS is a common benchmark, so
  the newer models may be tuned towards it. Cohere's repository even ships
  two FLEURS German samples as tests.
- **Runtime is the real question.** Neither model runs on whisper.cpp.
  Parakeet has ONNX exports (int8 included); running it in the app means
  ONNX Runtime (MIT, C++) or getting it to load in tract, which already runs
  the scan model. Cohere Nano is published for Transformers only; it would
  need an ONNX or ggml conversion first.
- Next step: run Moonshine Small DE and Parakeet int8 (ONNX) on the
  Motorola and the Mi 8 Lite with the ten test sentences, through ONNX
  Runtime or tract.

## Recommendation per device class

To be written from the tables (for #8). Rough target: a reminder text of
about 60 tokens should be ready within 10 seconds (≥ 6 tokens/s), and
speech should be transcribed faster than it was spoken (time / audio < 1).
