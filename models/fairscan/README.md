# FairScan document segmentation model

`fairscan-segmentation.onnx` detects the area of a document in a photo.

- **Source:** [pynicolas/fairscan-segmentation-model](https://github.com/pynicolas/fairscan-segmentation-model),
  release v1.2.0, file `fairscan-segmentation-model.pt`
  (SHA-256 `9d6a0407aafe23b4a0194464f6de0bf94b31f57b4b9b2a5532e605bc02e05f9f`).
  Trained on the [FairScan segmentation dataset](https://github.com/pynicolas/fairscan-segmentation-dataset).
- **Authors:** the FairScan authors.
- **License:** GNU GPL-3.0. Mentalibra is AGPL-3.0-or-later; GPL-3.0 section 13
  explicitly allows combining GPL-3.0 work with AGPL-3.0 work. The combined
  app is distributed under the AGPL, and this model keeps its GPL-3.0 terms.
- **Architecture:** DeepLabV3+ with a MobileNet v2 encoder, input
  `[1, 3, 256, 256]` (RGB, ImageNet mean/std normalization), output
  `[1, 1, 256, 256]` logits (positive = document).
- **Conversion:** exported from PyTorch to ONNX (opset 17, float32) with
  [`scripts/export-fairscan-onnx.py`](../../scripts/export-fairscan-onnx.py)
  using torch 2.15 and segmentation-models-pytorch 0.6
  (SHA-256 of the result
  `264b8b38696fd2dbc4d005e15f2a75aa797e619f170283bb098f126bde3b37e7`).
  No weights were changed.

To reproduce:

```sh
python3 -m venv venv && . venv/bin/activate
pip install torch segmentation-models-pytorch onnx
curl -LO https://github.com/pynicolas/fairscan-segmentation-model/releases/download/v1.2.0/fairscan-segmentation-model.pt
python scripts/export-fairscan-onnx.py fairscan-segmentation-model.pt fairscan-segmentation.onnx
```
