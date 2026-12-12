//! whisper.cpp benchmark run (issue #6).

use std::{path::Path, time::Instant};

use mentalibra_ai::{
    throughput::{audio_duration, real_time_factor},
    wer::word_error_rate,
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use super::{SttReport, rss_mb};

/// Whisper expects 16 kHz mono.
const SAMPLE_RATE: u32 = 16_000;

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn run(
    path: &Path,
    samples: &[f32],
    reference: Option<&str>,
    threads: Option<i32>,
) -> Result<SttReport, String> {
    let path = path.to_str().ok_or("model path is not UTF-8")?;
    let started = Instant::now();
    let ctx =
        WhisperContext::new_with_params(path, WhisperContextParameters::default()).map_err(err)?;
    let load_ms = started.elapsed().as_millis();
    let mut state = ctx.create_state().map_err(err)?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("de"));
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    if let Some(threads) = threads {
        params.set_n_threads(threads);
    }

    let processing_started = Instant::now();
    state.full(params, samples).map_err(err)?;
    let processing = processing_started.elapsed();

    let text = state
        .as_iter()
        .map(|segment| segment.to_string())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned();
    let audio = audio_duration(samples.len(), SAMPLE_RATE);
    Ok(SttReport {
        load_ms,
        audio_ms: audio.as_millis(),
        processing_ms: processing.as_millis(),
        real_time_factor: real_time_factor(processing, audio),
        rss_mb: rss_mb(),
        word_error_rate: reference.map(|reference| word_error_rate(reference, &text)),
        text,
    })
}
