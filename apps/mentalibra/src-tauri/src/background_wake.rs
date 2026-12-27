//! What Android calls when another device wakes this phone, or when it can be
//! woken at another address. See `Wake.kt`.
// JNI functions are called by name and take raw pointers from Android.
#![allow(unsafe_code)]

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    time::Instant,
};

use jni::{
    JNIEnv,
    objects::{JObject, JString},
    sys::{jboolean, jlong},
};
use mentalibra_household::received_wake_signals::ReceivedWakeSignals;

use crate::{
    android_context::with_context, background_sync::load_household,
    wake_system::android::install_context,
};

/// Needs no household: a phone that has just been woken has not loaded it.
static RECEIVED: ReceivedWakeSignals = ReceivedWakeSignals::new();

/// Lets Rust call Android. Returns whether that works from now on.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Wake_installContext(
    env: JNIEnv<'_>,
    this: JObject<'_>,
    context: JObject<'_>,
) -> jboolean {
    jboolean::from(install_context(&env, &this, &context).is_ok())
}

/// Returns after how many milliseconds to sync, or -1 not to.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Wake_receiveSignal(
    _env: JNIEnv<'_>,
    _this: JObject<'_>,
) -> jlong {
    let pause = RECEIVED.add(Instant::now());
    pause.map_or(-1, |pause| jlong::try_from(pause.as_millis()).unwrap_or(-1))
}

/// Tells the other devices. An empty address means that there is none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Wake_updateEndpoint(
    mut env: JNIEnv<'_>,
    _this: JObject<'_>,
    data_folder: JString<'_>,
    url: JString<'_>,
) {
    let mut read = |text| env.get_string(text).map(String::from);
    let (Ok(data_folder), Ok(url)) = (read(&data_folder), read(&url)) else {
        return;
    };
    // A panic must not reach Android.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let household = with_context(|| load_household(Path::new(&data_folder)));
        let url = Some(url).filter(|url| !url.is_empty());
        household.update_wake_endpoint(url);
    }));
}
