# Exports the FairScan segmentation model (PyTorch state dict) to ONNX.
# See models/fairscan/README.md.
#
# Usage: python scripts/export-fairscan-onnx.py <model.pt> <out.onnx>
import sys

import segmentation_models_pytorch as smp
import torch

pt, out = sys.argv[1], sys.argv[2]
model = smp.DeepLabV3Plus(
    encoder_name="mobilenet_v2", encoder_weights=None, in_channels=3, classes=1
)
model.load_state_dict(torch.load(pt, map_location="cpu"))
model.eval()
example = torch.randn(1, 3, 256, 256)
torch.onnx.export(
    model,
    (example,),
    out,
    input_names=["image"],
    output_names=["logits"],
    opset_version=17,
    dynamo=False,
)
print(f"Wrote {out} (torch {torch.__version__}, smp {smp.__version__})")
