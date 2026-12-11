//! Runs the real FairScan model on synthetic photos: a white sheet on a dark
//! table. No real documents in tests.

use std::time::Duration;

use mentalibra_scan::{Detector, MODEL_SIZE};

/// 640×480 frame, dark brown background, white sheet from (160,90) to (479,399).
fn synthetic_photo() -> (Vec<u8>, usize, usize) {
    let (w, h) = (640, 480);
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let sheet = (160..480).contains(&x) && (90..400).contains(&y);
            let pixel = if sheet {
                [245, 245, 240]
            } else {
                // Some texture so the background is not a flat colour.
                let grain = ((x * 7 + y * 13) % 23) as u8;
                [70 + grain, 45 + grain / 2, 30]
            };
            rgb.extend_from_slice(&pixel);
        }
    }
    (rgb, w, h)
}

#[test]
fn finds_the_sheet() {
    let detector = Detector::fairscan().unwrap();
    let (rgb, w, h) = synthetic_photo();
    let detection = detector.detect(&rgb, w, h).unwrap();
    assert_eq!(detection.mask.width, MODEL_SIZE);
    assert_eq!(detection.mask.height, MODEL_SIZE);
    assert!(detection.duration > Duration::ZERO);
    let coverage = detection.mask.coverage();
    // The sheet covers (320*310)/(640*480) ≈ 32 % of the frame.
    assert!((0.2..0.45).contains(&coverage), "coverage {coverage}");
    let b = detection.mask.bounding_box().expect("no document found");
    // Expected box at model scale: x 64..191, y 48..213 (±8 px).
    let near = |got: usize, want: usize| got.abs_diff(want) <= 8;
    assert!(near(b.left, 64) && near(b.right, 191), "{b:?}");
    assert!(near(b.top, 48) && near(b.bottom, 213), "{b:?}");
}

#[test]
fn empty_table_has_no_document() {
    let detector = Detector::fairscan().unwrap();
    let (w, h) = (320, 240);
    let rgb: Vec<u8> = [70u8, 45, 30].repeat(w * h);
    let detection = detector.detect(&rgb, w, h).unwrap();
    assert!(
        detection.mask.coverage() < 0.05,
        "{}",
        detection.mask.coverage()
    );
}
