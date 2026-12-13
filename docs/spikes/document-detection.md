# Spike #7 – Document detection in Rust (FairScan model)

Issue: [#7](https://github.com/mentalibra/mentalibra/issues/7)

## What was built

- The FairScan segmentation model (DeepLabV3+ / MobileNet v2, GPL-3.0) was
  exported from PyTorch to ONNX, see [`models/fairscan/`](../../models/fairscan/README.md).
- `crates/scan` runs it with [tract](https://github.com/sonos/tract), a pure
  Rust inference engine (MIT/Apache-2.0): no Google ML Kit, no TensorFlow
  Lite, no native libraries, same code on Android and Windows.
  - `preprocess`: bilinear resize to 256×256 and ImageNet normalization,
    as in FairScan's training script.
  - `mask`: logits → document mask, coverage and bounding box.
  - `detector`: loads the model once and runs it per frame.
- App: page **Scan test** (link on the start screen). "Measure 20 frames"
  runs the model on a synthetic photo and shows load time and
  min/median/max per frame; "Try a photo" shows the detected area on a photo.
  Nothing is stored or sent.

## Findings so far

| Model variant | Size | tract on a cloud x86 CPU (1 thread) |
| --- | --- | --- |
| ONNX float32 (used) | 17.5 MB | 69 ms per frame, 127 ms to load |
| ONNX int8 (dynamic quantization) | 4.6 MB | 536 ms per frame |
| ONNX float16 | 8.8 MB | far slower (no native f16 on x86) |
| TFLite as published by FairScan | 4.9 MB | does not load in `tract-tflite` (quantized convolutions) |

- float32 is the only usable variant today. It adds about 17 MB to the app;
  the APK grows accordingly for as long as the spike page ships.
- FairScan's Android app normalizes inputs to −1..1, its training script uses
  ImageNet statistics; we follow the training script.
- Live detection in the camera preview needs roughly 10 frames per second,
  so about 100 ms per frame or less on the phone.

## Measure on real devices

1. Install the test build from the pull request's CI run.
2. Open **Scan test**, press **Measure 20 frames** three times and note the
   median of the last run (the first run includes warm-up).
3. Pick a photo of a sheet of paper on a table (no real documents) and check
   that the green box matches the sheet.

| Device | Load (ms) | Median per frame (ms) | Box correct? |
| --- | --- | --- | --- |
| Phone 1 | | | |
| Phone 2 | | | |
| Low-end test phone (Mi 8 Lite) | 3855 | ~1750 | – (photo not shown, see below) |
| Dell XPS (Windows) | 818 | 778 (runs: 722, 761, 778) | 54 % area for a sheet held up to the webcam; photo not shown |

Measured on 2026-12-12 with the nightly build.

- The picked photo and the green box did not show: the app's CSP did not
  allow `blob:` images. Fixed; the box has to be checked again.
- The Dell is about 11× slower than the cloud measurement (69 ms). The size
  optimized release profile is **not** the cause: a release build with the
  same profile runs at 61 ms per frame on a cloud x86 CPU. Open: repeat on
  mains power with Windows' "best performance" mode, and check whether
  tract's AVX2/FMA kernels are used in the Windows build.
- A photo of a window was taken for a document (32 % area). Expected for a
  segmentation model without a confidence threshold; M1 needs one.

## Decision: live preview or after the shot

To be made from the table above (for #8): at ≤ 100 ms per frame on the
low-end phone, detect live in the preview; otherwise detect once after the
shot and let the person adjust the corners.

## Licensing

- The model is GPL-3.0; Mentalibra is AGPL-3.0-or-later. GPL-3.0 section 13
  allows combining the two; the app as a whole is distributed under the AGPL
  and the model file keeps its GPL-3.0 license (copy in `models/fairscan/LICENSE`).
- Attribution: name the FairScan authors and link the model and dataset
  repositories in the app's about/licenses screen and in the README.
- Distributing the app means offering the model's source form too: the
  original `.pt` weights, the training script and our export script are
  public, which covers it.
