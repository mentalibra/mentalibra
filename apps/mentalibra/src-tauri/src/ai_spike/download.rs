//! Resumable model download with retries.
//!
//! Hugging Face answers `429 Too Many Requests` after a few gigabytes from one
//! address, and phones switch networks mid-download. Both must not throw away
//! what was already downloaded: the `.part` file is resumed with a `Range`
//! request and the download is retried after a wait.

use std::time::Duration;

/// How many times a download is tried before giving up.
pub const MAX_ATTEMPTS: u32 = 8;

/// The longest wait between two attempts.
pub const MAX_WAIT: Duration = Duration::from_secs(300);

/// What to do with an HTTP status of a download request.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 200: the whole file follows; start the `.part` file from scratch.
    Restart,
    /// 206: the rest of the file follows; append to the `.part` file.
    Append,
    /// 416: the `.part` file already holds the whole file.
    Complete,
    /// 408, 429 and 5xx: wait and try again.
    Retry,
    /// Anything else: give up.
    Fail,
}

pub fn outcome(status: u16) -> Outcome {
    match status {
        200 => Outcome::Restart,
        206 => Outcome::Append,
        416 => Outcome::Complete,
        408 | 429 | 500..=599 => Outcome::Retry,
        _ => Outcome::Fail,
    }
}

/// Wait before attempt `attempt + 1` (attempts count from 1). A server's
/// `Retry-After` in seconds wins; otherwise 2 s, 4 s, 8 s … Both are capped at
/// [`MAX_WAIT`].
pub fn wait_before_retry(attempt: u32, retry_after: Option<&str>) -> Duration {
    let from_server = retry_after.and_then(|v| v.trim().parse::<u64>().ok());
    let seconds = from_server.unwrap_or_else(|| 2u64.saturating_pow(attempt.max(1)));
    Duration::from_secs(seconds).min(MAX_WAIT)
}

/// Total file size from a `Content-Range: bytes 100-199/1234` header.
pub fn total_from_content_range(value: &str) -> Option<u64> {
    value.rsplit_once('/')?.1.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses() {
        assert_eq!(outcome(200), Outcome::Restart);
        assert_eq!(outcome(206), Outcome::Append);
        assert_eq!(outcome(416), Outcome::Complete);
        assert_eq!(outcome(408), Outcome::Retry);
        assert_eq!(outcome(429), Outcome::Retry);
        assert_eq!(outcome(500), Outcome::Retry);
        assert_eq!(outcome(503), Outcome::Retry);
        assert_eq!(outcome(599), Outcome::Retry);
        assert_eq!(outcome(404), Outcome::Fail);
        assert_eq!(outcome(403), Outcome::Fail);
        assert_eq!(outcome(600), Outcome::Fail);
        assert_eq!(outcome(499), Outcome::Fail);
    }

    #[test]
    fn backoff_doubles_and_is_capped() {
        assert_eq!(wait_before_retry(1, None), Duration::from_secs(2));
        assert_eq!(wait_before_retry(2, None), Duration::from_secs(4));
        assert_eq!(wait_before_retry(3, None), Duration::from_secs(8));
        assert_eq!(wait_before_retry(0, None), Duration::from_secs(2));
        assert_eq!(wait_before_retry(9, None), MAX_WAIT);
        assert_eq!(wait_before_retry(64, None), MAX_WAIT);
    }

    #[test]
    fn retry_after_wins_and_is_capped() {
        assert_eq!(wait_before_retry(1, Some("30")), Duration::from_secs(30));
        assert_eq!(wait_before_retry(5, Some(" 7 ")), Duration::from_secs(7));
        assert_eq!(wait_before_retry(1, Some("3600")), MAX_WAIT);
        // HTTP dates are not parsed; fall back to the backoff.
        assert_eq!(
            wait_before_retry(2, Some("Wed, 21 Oct 2026 07:28:00 GMT")),
            Duration::from_secs(4)
        );
    }

    #[test]
    fn content_range_total() {
        assert_eq!(total_from_content_range("bytes 100-199/1234"), Some(1234));
        assert_eq!(total_from_content_range("bytes */1234"), Some(1234));
        assert_eq!(total_from_content_range("bytes 0-9/*"), None);
        assert_eq!(total_from_content_range("garbage"), None);
    }
}
