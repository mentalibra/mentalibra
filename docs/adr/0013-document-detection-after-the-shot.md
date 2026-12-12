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
| Cloud x86, 1 thread (opt-level 3) | 127 ms | 69 ms |
| Dell XPS (Windows) | 818 ms | ~760 ms |
| Xiaomi Mi 8 Lite | 3855 ms | ~1750 ms |

The device builds are release builds with `opt-level = "s"` (size), while the
cloud number came from an optimized build. A tenfold gap on a fast laptop
points to the optimization level rather than the hardware. The "Try a photo"
view did not show the image because the content security policy allows
`img-src 'self' data:` only.

## Proposed decision

- **v1 detects once after the shot**, then the person can adjust the four
  corners before the page is straightened and saved (encrypted, no
  unencrypted intermediate files). Even 1.75 s on the Mi 8 Lite is fine for
  that.
- **Live preview is a later improvement**, enabled per device only when the
  measured time per frame is ≤ 100 ms (or a reduced rate of 2–3 detections
  per second looks acceptable).
- Build tract and `crates/scan` with `opt-level = 3` in release builds
  (per-package profile override), keep `"s"` for the rest. Re-measure the
  Mi 8 Lite and the Dell after that change.
- Fix the content security policy for the photo preview (allow the image
  source the page actually uses, for example `blob:`), without opening it to
  remote images.

## Open before acceptance

- Numbers after the opt-level change; "box correct?" on real photos.
- Whether int8 becomes viable on ARM (it was slower on x86).

## Consequences

- The scan flow gets a corner-editing step in its design.
- The 17 MB model stays in the app for now; moving it behind a feature flag
  or a download is a separate question (APK size).
