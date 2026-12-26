//! What Android calls when an alarm rings, or when it has forgotten the alarm.
//! See `Reminders.kt`.
// JNI functions are called by name and take raw pointers from Android.
#![allow(unsafe_code)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::{
    JNIEnv,
    objects::{JObject, JString},
    sys::jboolean,
};
use mentalibra_core::reminder::AlarmKind;

use crate::{
    android_context::with_context,
    background_sync::load_household,
    reminder_system::android::install_context,
    sync::{SyncedHousehold, open_today},
};

/// Lets Rust call Android. Returns whether that works from now on.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Reminders_installContext(
    env: JNIEnv<'_>,
    this: JObject<'_>,
    context: JObject<'_>,
) -> jboolean {
    jboolean::from(install_context(&env, &this, &context).is_ok())
}

/// Somebody has tapped on a reminder while the app was open.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Reminders_openToday(
    _env: JNIEnv<'_>,
    _this: JObject<'_>,
) {
    let _ = catch_unwind(open_today);
}

/// Shows what is due. Returns whether there was anything.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Reminders_sendReminders(
    env: JNIEnv<'_>,
    _this: JObject<'_>,
    data_folder: JString<'_>,
    is_test: jboolean,
) -> jboolean {
    let kind = match is_test {
        0 => AlarmKind::NextReminder,
        _ => AlarmKind::Test,
    };
    let sent = run(env, &data_folder, |household| {
        household.reminders.send_reminders(kind)
    });
    jboolean::from(sent.unwrap_or(false))
}

/// After a restart of the phone or an update of the app the alarm is gone,
/// and another time or time zone makes it wrong.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Reminders_planReminders(
    env: JNIEnv<'_>,
    _this: JObject<'_>,
    data_folder: JString<'_>,
) {
    run(env, &data_folder, |household| {
        household.reminders.plan_reminders();
    });
}

/// A panic must not reach Android.
fn run<T>(
    mut env: JNIEnv<'_>,
    data_folder: &JString<'_>,
    interaction: impl FnOnce(&SyncedHousehold) -> T,
) -> Option<T> {
    let data_folder = String::from(env.get_string(data_folder).ok()?);
    catch_unwind(AssertUnwindSafe(|| {
        with_context(|| interaction(load_household(data_folder.as_ref())))
    }))
    .ok()
}
