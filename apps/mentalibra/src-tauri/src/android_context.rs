//! Keeps short work in the background away from the moment in which Tauri
//! replaces the context of Android (see `BackgroundSync.kt`). Without one, the
//! key store ends the app.

use std::sync::{Condvar, Mutex, PoisonError};

static IS_MISSING: Mutex<bool> = Mutex::new(false);
static INSTALLED: Condvar = Condvar::new();

/// Runs something that takes a moment only: the app waits for it before it
/// opens its page. Must not be called from within.
pub fn with_context<T>(work: impl FnOnce() -> T) -> T {
    let is_missing = IS_MISSING.lock().unwrap_or_else(PoisonError::into_inner);
    let _present = INSTALLED
        .wait_while(is_missing, |is_missing| *is_missing)
        .unwrap_or_else(PoisonError::into_inner);
    work()
}

/// Call before the context is released and after there is one again.
#[cfg(any(test, target_os = "android"))]
pub fn set_missing(is_missing: bool) {
    *IS_MISSING.lock().unwrap_or_else(PoisonError::into_inner) = is_missing;
    INSTALLED.notify_all();
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Duration};

    use super::*;

    #[test]
    fn work_waits_for_the_context() {
        assert_eq!(with_context(|| 1), 1);
        set_missing(true);
        let (sender, results) = mpsc::channel();
        let working = thread::spawn(move || with_context(|| sender.send(2).unwrap()));
        assert!(results.recv_timeout(Duration::from_millis(50)).is_err());
        set_missing(false);
        assert_eq!(results.recv_timeout(Duration::from_secs(10)), Ok(2));
        working.join().unwrap();
    }
}
