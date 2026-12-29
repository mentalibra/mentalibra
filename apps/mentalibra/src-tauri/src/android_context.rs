//! Keeps short work in the background away from the moment in which Tauri
//! replaces the context of Android (see `BackgroundSync.kt`). Without one, the
//! key store ends the app.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use mentalibra_store::keystore_provider::KeystoreProvider;

static CONTEXT: Mutex<ContextUse> = Mutex::new(ContextUse {
    is_missing: false,
    users: 0,
});
static CHANGED: Condvar = Condvar::new();

struct ContextUse {
    is_missing: bool,
    users: usize,
}

/// Runs something that takes a moment only: the app waits for it before it
/// opens its page. May be called from within, and by several threads at once.
pub fn with_context<T>(work: impl FnOnce() -> T) -> T {
    let context = read_context();
    CHANGED
        .wait_while(context, |context| context.is_missing)
        .unwrap_or_else(PoisonError::into_inner)
        .users += 1;
    let _leaving = Leaving;
    work()
}

/// The key store of this device. Every call to it waits for the context.
pub fn system_keystore(service: &str) -> KeystoreProvider {
    KeystoreProvider::for_this_system(service).guarded_by(|call| with_context(call))
}

/// Call before the context is released and after there is one again. Waits
/// until nobody uses it. Whoever does may still wait for others that need it,
/// so they get in until then.
#[cfg(any(test, target_os = "android"))]
pub fn set_missing(is_missing: bool) {
    let context = read_context();
    CHANGED
        .wait_while(context, |context| context.users > 0)
        .unwrap_or_else(PoisonError::into_inner)
        .is_missing = is_missing;
    CHANGED.notify_all();
}

fn read_context() -> MutexGuard<'static, ContextUse> {
    CONTEXT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Also after a panic.
struct Leaving;

impl Drop for Leaving {
    fn drop(&mut self) {
        read_context().users -= 1;
        CHANGED.notify_all();
    }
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

        // The other way round: the context stays as long as somebody uses it,
        // also for whoever comes in meanwhile.
        let (finish, finished) = mpsc::channel();
        let (sender, results) = mpsc::channel();
        let releasing = with_context(|| {
            let releasing = thread::spawn(move || {
                set_missing(true);
                finish.send(()).unwrap();
            });
            assert!(finished.recv_timeout(Duration::from_millis(50)).is_err());
            let joining = thread::spawn(move || with_context(|| sender.send(3).unwrap()));
            assert_eq!(results.recv_timeout(Duration::from_secs(10)), Ok(3));
            joining.join().unwrap();
            assert_eq!(with_context(|| 4), 4);
            releasing
        });
        assert_eq!(finished.recv_timeout(Duration::from_secs(10)), Ok(()));
        releasing.join().unwrap();
        set_missing(false);
    }
}
