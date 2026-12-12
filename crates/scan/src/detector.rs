//! Loads the segmentation model and runs it on frames.

use std::time::{Duration, Instant};

use tract_onnx::prelude::*;

use crate::{MODEL_SIZE, Mask, preprocess::to_model_input};

/// The FairScan model in ONNX format, see `models/fairscan/README.md`.
pub const FAIRSCAN_ONNX: &[u8] =
    include_bytes!("../../../models/fairscan/fairscan-segmentation.onnx");

/// Loading or running the model failed.
#[derive(Debug, thiserror::Error)]
#[error("document detection failed: {0}")]
pub struct ScanError(String);

impl From<TractError> for ScanError {
    fn from(error: TractError) -> Self {
        ScanError(format!("{error:#}"))
    }
}

/// Result of one detection.
#[derive(Debug, Clone)]
pub struct Detection {
    /// Document mask at model resolution (`MODEL_SIZE`²).
    pub mask: Mask,
    /// Time for preprocessing and inference.
    pub duration: Duration,
}

/// A loaded, optimized model.
#[derive(Debug)]
pub struct Detector {
    plan: std::sync::Arc<TypedRunnableModel>,
}

impl Detector {
    /// Loads the built-in FairScan model.
    pub fn fairscan() -> Result<Self, ScanError> {
        Self::from_onnx(FAIRSCAN_ONNX)
    }

    /// Loads an ONNX model with input `[1, 3, 256, 256]` and output `[1, 1, 256, 256]`.
    pub fn from_onnx(mut bytes: &[u8]) -> Result<Self, ScanError> {
        let size = MODEL_SIZE;
        let plan = tract_onnx::onnx()
            .model_for_read(&mut bytes)?
            .with_input_fact(0, f32::fact([1, 3, size, size]).into())?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self { plan })
    }

    /// Detects the document in an RGB frame (3 bytes per pixel, row-major).
    pub fn detect(&self, rgb: &[u8], width: usize, height: usize) -> Result<Detection, ScanError> {
        let started = Instant::now();
        let input = to_model_input(rgb, width, height);
        let input = Tensor::from_shape(&[1, 3, MODEL_SIZE, MODEL_SIZE], &input)?;
        let outputs = self.plan.run(tvec!(input.into()))?;
        let view = outputs[0].try_as_plain_ram()?;
        let mask = Mask::from_logits(view.as_slice::<f32>()?, MODEL_SIZE, MODEL_SIZE);
        Ok(Detection {
            mask,
            duration: started.elapsed(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_is_not_a_model() {
        let error = Detector::from_onnx(b"not a model").unwrap_err();
        assert!(error.to_string().starts_with("document detection failed: "));
    }
}
