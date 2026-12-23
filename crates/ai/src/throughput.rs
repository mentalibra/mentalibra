//! Throughput figures for the model benchmarks.

use std::time::Duration;

/// Items (tokens, seconds of audio, …) per second; 0.0 for a zero duration.
pub fn per_second(items: usize, duration: Duration) -> f64 {
    let seconds = duration.as_secs_f64();
    if seconds == 0.0 {
        0.0
    } else {
        items as f64 / seconds
    }
}

/// Real-time factor of speech recognition: processing time divided by audio
/// length. Below 1.0 is faster than real time; 0.0 for empty audio.
pub fn real_time_factor(processing: Duration, audio: Duration) -> f64 {
    let audio = audio.as_secs_f64();
    if audio == 0.0 {
        0.0
    } else {
        processing.as_secs_f64() / audio
    }
}

/// Length of mono audio with the given sample count and rate.
pub fn audio_duration(samples: usize, sample_rate: u32) -> Duration {
    if sample_rate == 0 {
        return Duration::ZERO;
    }
    Duration::from_secs_f64(samples as f64 / f64::from(sample_rate))
}

/// Whisper's encoder context for a full 30 s window.
pub const WHISPER_FULL_AUDIO_CTX: i32 = 1500;

/// Encoder context for audio of this length. Whisper always encodes a 30 s
/// window (1500 frames, 50 per second), which makes short sentences as slow
/// as long ones. This fits the window to the audio plus a margin of 128
/// frames (2.56 s; 64 made Whisper repeat a sentence in the device test).
/// whisper.cpp's `audio_ctx` option takes the result.
pub fn whisper_audio_ctx(audio: Duration) -> i32 {
    let frames = (audio.as_secs_f64() * 50.0).ceil() as i32 + 128;
    frames.min(WHISPER_FULL_AUDIO_CTX)
}

/// Threads for a model run: all cores up to 8 (more rarely helps and starves
/// the rest of the device), at least 1.
pub fn model_threads(available: usize) -> i32 {
    available.clamp(1, 8) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_per_second() {
        assert_eq!(per_second(50, Duration::from_secs(2)), 25.0);
        assert_eq!(per_second(3, Duration::from_millis(500)), 6.0);
    }

    #[test]
    fn zero_duration_gives_zero() {
        assert_eq!(per_second(10, Duration::ZERO), 0.0);
    }

    #[test]
    fn real_time_factor_compares_processing_to_audio() {
        assert_eq!(
            real_time_factor(Duration::from_secs(1), Duration::from_secs(4)),
            0.25
        );
        assert_eq!(
            real_time_factor(Duration::from_secs(6), Duration::from_secs(3)),
            2.0
        );
        assert_eq!(
            real_time_factor(Duration::from_secs(1), Duration::ZERO),
            0.0
        );
    }

    #[test]
    fn audio_duration_from_samples() {
        assert_eq!(audio_duration(32_000, 16_000), Duration::from_secs(2));
        assert_eq!(audio_duration(8_000, 16_000), Duration::from_millis(500));
        assert_eq!(audio_duration(100, 0), Duration::ZERO);
    }

    #[test]
    fn audio_ctx_fits_short_audio() {
        assert_eq!(whisper_audio_ctx(Duration::ZERO), 128);
        assert_eq!(whisper_audio_ctx(Duration::from_secs(4)), 328);
        assert_eq!(whisper_audio_ctx(Duration::from_millis(4010)), 329);
        assert_eq!(whisper_audio_ctx(Duration::from_secs(27)), 1478);
    }

    #[test]
    fn audio_ctx_is_capped_at_the_full_window() {
        assert_eq!(whisper_audio_ctx(Duration::from_millis(27_440)), 1500);
        assert_eq!(whisper_audio_ctx(Duration::from_millis(27_460)), 1500);
        assert_eq!(whisper_audio_ctx(Duration::from_secs(29)), 1500);
        assert_eq!(whisper_audio_ctx(Duration::from_secs(120)), 1500);
    }

    #[test]
    fn threads_use_the_cores_up_to_eight() {
        assert_eq!(model_threads(0), 1);
        assert_eq!(model_threads(1), 1);
        assert_eq!(model_threads(4), 4);
        assert_eq!(model_threads(8), 8);
        assert_eq!(model_threads(16), 8);
    }
}
