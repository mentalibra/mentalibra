# 0009 – Language model and speech recognition in one app (shared ggml)

- Status: accepted
- Date: 2026-12-19

## Context

Spikes [#5](https://github.com/mentalibra/mentalibra/issues/5) and
[#6](https://github.com/mentalibra/mentalibra/issues/6) use the Rust bindings
`llama-cpp-2` (llama.cpp) and `whisper-rs` (whisper.cpp). Each binding builds
its own copy of ggml, the tensor library both engines are based on. Linking
both into the app fails with hundreds of duplicate symbols, so the spikes ship
two separate test builds (`spike-llm`, `spike-stt`). See
[docs/spikes/local-ai.md](../spikes/local-ai.md).

The real app needs both engines in one installable app on Android and
Windows, must run on cheap phones (ADR 0004), and must stay free of
proprietary parts and publishable on F-Droid (ADR 0007). F-Droid builds from
source and does not accept native code downloaded at runtime.

## Options

1. **One shared ggml, built by us.** A small sys crate in the workspace builds
   ggml once (CMake, same flags for both). llama.cpp is linked against it via
   `llama-cpp-sys-2`'s `system-ggml` mode; `whisper-rs-sys` needs a patch (or
   a `[patch]` fork) to do the same. Both engines must be pinned to versions
   that agree on the ggml API.
   - One copy of ggml in the APK (smaller), one place for CPU/Vulkan flags.
   - Ongoing work: whenever llama.cpp or whisper.cpp moves, the ggml versions
     must match again. Upstream also vendors ggml in both projects, so
     matching tags usually exist.
2. **Each engine in its own shared library.** Build `libmentalibra_llm.so`
   and `libmentalibra_stt.so`, each with its own ggml linked statically with
   hidden symbols, exporting only a small C API; the app loads them with
   `dlopen`/`LoadLibrary`.
   - No version coupling between the engines.
   - Two copies of ggml (about 2–4 MB more per ABI), extra build plumbing in
     Gradle and the Windows bundler, an unsafe FFI boundary we own.
3. **Separate process for one engine.** Not practical on Android (no
   long-lived child processes without a service), so not considered further.
4. **Pure Rust engine for one side** (for example candle's Whisper, or
   tract). No C toolchain conflict, but slower on ARM CPUs today and not
   measured. Worth re-checking for speech later, not as the v1 path.

## Decision

Option 1: build ggml once and link both engines against it. Keep option 2 as
the fallback if the patch for `whisper-rs-sys` turns out to be large or the
two engines cannot be pinned to a common ggml.

Before M2 a short follow-up spike (about 1–2 days) proves it: one Android and
one Windows build with both engines, the spike pages for #5 and #6 working in
the same app.

Release cadence (June to December 2026): llama.cpp publishes several builds
a day and syncs ggml about weekly; whisper.cpp syncs ggml every one to two
weeks and releases about monthly. So a llama.cpp build matching whisper.cpp's
ggml practically always exists. A new llama.cpp feature (for example a new
model architecture) may have to wait one to four weeks for whisper.cpp to
catch up, or whisper.cpp is built from a commit instead of a release. The
size saved by one ggml copy is small (estimated 2–4 MB per ABI, not
measured), so the main reason for option 1 is one place for build settings.

## Consequences

- Dependency updates of llama.cpp and whisper.cpp happen together, in one
  pull request, with the CI test builds for both platforms.
- GPU acceleration (Vulkan, for example on the Dell's RTX 3050) is set once
  for both engines in the shared ggml build.
- Until the follow-up spike lands, AI features stay behind the spike
  features and the nightly ships without them.
