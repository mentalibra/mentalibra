//! whisper.cpp benchmark run (issue #6).

use std::{path::Path, time::Instant};

use mentalibra_ai::{
    throughput::{
        WHISPER_FULL_AUDIO_CTX, audio_duration, model_threads, real_time_factor, whisper_audio_ctx,
    },
    wer::{drop_repeated_sentences, word_error_rate},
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
    fit_window: bool,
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
    let threads = threads.unwrap_or_else(|| {
        model_threads(std::thread::available_parallelism().map_or(1, |n| n.get()))
    });
    params.set_n_threads(threads);
    let audio = audio_duration(samples.len(), SAMPLE_RATE);
    let audio_ctx = if fit_window {
        whisper_audio_ctx(audio)
    } else {
        WHISPER_FULL_AUDIO_CTX
    };
    params.set_audio_ctx(audio_ctx);
    // One short sentence per recording: one segment, no carried-over text.
    // Both curb the repetitions seen with a shortened window.
    params.set_single_segment(true);
    params.set_no_context(true);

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
    // Whisper sometimes repeats a sentence with a shortened window.
    let text = drop_repeated_sentences(&text);
    Ok(SttReport {
        load_ms,
        audio_ms: audio.as_millis(),
        processing_ms: processing.as_millis(),
        real_time_factor: real_time_factor(processing, audio),
        rss_mb: rss_mb(),
        threads,
        audio_ctx,
        word_error_rate: reference.map(|reference| word_error_rate(reference, &text)),
        text,
    })
}
