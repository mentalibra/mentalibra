//! Tauri commands for the M0 document detection spike (issue #7).
//!
//! Measures how fast the FairScan model runs on this device and shows the
//! detected area for a picked photo. Nothing is stored.

use std::time::Instant;

use mentalibra_scan::Detector;
use serde::Serialize;
use tauri::State;
use tokio::sync::OnceCell;

/// The model, loaded on first use.
#[derive(Debug, Default)]
pub struct ScanState {
    detector: OnceCell<(Detector, u128)>,
}

#[derive(Debug, Serialize)]
pub struct Benchmark {
    load_ms: u128,
    frames: usize,
    min_ms: f64,
    median_ms: f64,
    max_ms: f64,
    threads: usize,
}

#[derive(Debug, Serialize)]
pub struct Found {
    duration_ms: f64,
    coverage: f32,
    /// left, top, right, bottom as fractions of the image (0..1).
    bounds: Option<[f32; 4]>,
}

async fn detector(state: &ScanState) -> Result<&(Detector, u128), String> {
    state
        .detector
        .get_or_try_init(|| async {
            tauri::async_runtime::spawn_blocking(|| {
                let started = Instant::now();
                let detector = Detector::fairscan().map_err(|e| e.to_string())?;
                Ok((detector, started.elapsed().as_millis()))
            })
            .await
            .map_err(|e| e.to_string())?
        })
        .await
}

/// A synthetic 640×480 photo: white sheet on a dark table.
fn synthetic_photo() -> (Vec<u8>, usize, usize) {
    let (w, h) = (640, 480);
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let sheet = (160..480).contains(&x) && (90..400).contains(&y);
            let grain = ((x * 7 + y * 13) % 23) as u8;
            let pixel = if sheet {
                [245, 245, 240]
            } else {
                [70 + grain, 45 + grain / 2, 30]
            };
            rgb.extend_from_slice(&pixel);
        }
    }
    (rgb, w, h)
}

#[tauri::command]
pub async fn scan_spike_benchmark(
    state: State<'_, ScanState>,
    frames: usize,
) -> Result<Benchmark, String> {
    let frames = frames.clamp(1, 100);
    let (detector, load_ms) = detector(&state).await?;
    let (rgb, w, h) = synthetic_photo();
    // The detector is borrowed from managed state, which lives as long as the
    // app; run on this async task to keep the borrow simple.
    let mut times = Vec::with_capacity(frames);
    for _ in 0..frames {
        let detection = detector.detect(&rgb, w, h).map_err(|e| e.to_string())?;
        times.push(detection.duration.as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    Ok(Benchmark {
        load_ms: *load_ms,
        frames,
        min_ms: times[0],
        median_ms: times[times.len() / 2],
        max_ms: times[times.len() - 1],
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
    })
}

#[tauri::command]
pub async fn scan_spike_detect(
    state: State<'_, ScanState>,
    rgb: Vec<u8>,
    width: usize,
    height: usize,
) -> Result<Found, String> {
    if width == 0 || height == 0 || rgb.len() != width * height * 3 {
        return Err("invalid image".into());
    }
    let (detector, _) = detector(&state).await?;
    let detection = detector
        .detect(&rgb, width, height)
        .map_err(|e| e.to_string())?;
    let mask = &detection.mask;
    let (mw, mh) = (mask.width as f32, mask.height as f32);
    Ok(Found {
        duration_ms: detection.duration.as_secs_f64() * 1000.0,
        coverage: mask.coverage(),
        bounds: mask.bounding_box().map(|b| {
            [
                b.left as f32 / mw,
                b.top as f32 / mh,
                (b.right + 1) as f32 / mw,
                (b.bottom + 1) as f32 / mh,
            ]
        }),
    })
}
