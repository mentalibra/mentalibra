//! Document detection for scanning, shared by Android and Windows.
//!
//! M0 spike (issue #7): runs the FairScan segmentation model
//! (DeepLabV3+ with a MobileNet v2 encoder, GPL-3.0, by the FairScan authors)
//! with [tract](https://github.com/sonos/tract), a pure Rust inference engine.
//! No Google ML Kit, no native libraries. See `models/fairscan/README.md`.
//!
//! - [`preprocess`]: camera frame (RGB) → model input.
//! - [`mask`]: model output → document mask and its bounding box.
//! - [`detector`]: loads the model and runs it.

pub mod detector;
pub mod mask;
pub mod preprocess;

pub use detector::{Detection, Detector, ScanError};
pub use mask::{BoundingBox, Mask};

/// Side length of the square model input and output, in pixels.
pub const MODEL_SIZE: usize = 256;
