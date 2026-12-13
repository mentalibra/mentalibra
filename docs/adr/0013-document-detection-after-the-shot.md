# 0013 – Document detection after the shot, live preview later

- Status: proposed
- Date: 2026-12-12

## Context

Spike [#7](https://github.com/mentalibra/mentalibra/issues/7) runs the
FairScan segmentation model (ONNX float32, 17.5 MB) with tract, pure Rust.
Live detection in the camera preview needs about **100 ms per frame** on the
low-end phone. Measured on real devices:

| Device | Load | Per frame |
| --- | --- | --- |
| Cloud x86, 1 thread, release profile | 114 ms | 61 ms |
| Dell XPS (Windows) | 818 ms | ~778 ms |
| Xiaomi Mi 8 Lite | 3855 ms | ~1750 ms |

A release build with the current profile (`opt-level = "s"`) is fast on a
cloud x86 CPU, so the optimization level is not the cause. Why the Dell is
more than ten times slower is open: possible causes are the Windows power
mode on battery, or tract's AVX2/FMA kernels not being used in the MSVC
build. The photo preview not showing is fixed separately (content security
policy, PR #64).

## Proposed decision

- **v1 detects once after the shot**, then the person can adjust the four
  corners before the page is straightened and saved (encrypted, no
  unencrypted intermediate files). Even 1.75 s on the Mi 8 Lite is fine for
  that.
- **Live preview is a later improvement**, enabled per device only when the
  measured time per frame is ≤ 100 ms (or a reduced rate of 2–3 detections
  per second looks acceptable).
- Find the cause of the slow Dell numbers before deciding about live
  preview: repeat on mains power with the "best performance" mode, and
  check which tract kernels the Windows build selects. The Android numbers
  are then re-read in that light.

## Open before acceptance

- Cause of the Dell gap and its effect on the phone numbers; "box correct?"
  on real photos.
- Whether int8 becomes viable on ARM (it was slower on x86).

## Consequences

- The scan flow gets a corner-editing step in its design.
- The 17 MB model stays in the app for now; moving it behind a feature flag
  or a download is a separate question (APK size).
