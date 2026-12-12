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
}
