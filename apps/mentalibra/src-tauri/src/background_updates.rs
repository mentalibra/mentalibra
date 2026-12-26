//! What Android calls to keep the app up to date. See `Updates.kt`.
//!
//! None of this touches the household or the key store: an update may be what
//! repairs them.
// JNI functions are called by name and take raw pointers from Android.
#![allow(unsafe_code)]

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

use jni::{
    JNIEnv,
    objects::{JObject, JString},
    sys::jboolean,
};
use mentalibra_update::{update::LookOutcome, update_interactors::UpdateInteractors};

use crate::{
    sync::announce_update,
    update_system::{android::install_context, updates_in},
};

/// Lets Rust call Android. Returns whether that works from now on.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Updates_installContext(
    env: JNIEnv<'_>,
    this: JObject<'_>,
    context: JObject<'_>,
) -> jboolean {
    jboolean::from(install_context(&env, &this, &context).is_ok())
}

/// Looks for an update and downloads it, if it is time.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Updates_lookForUpdate(
    env: JNIEnv<'_>,
    _this: JObject<'_>,
    data_folder: JString<'_>,
) {
    run(env, &data_folder, |updates| {
        if updates.look_for_update() == LookOutcome::Ready {
            announce_update();
        }
    });
}

/// Installs an update that is ready, or tells about it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Updates_finishUpdate(
    env: JNIEnv<'_>,
    _this: JObject<'_>,
    data_folder: JString<'_>,
) {
    run(env, &data_folder, |updates| {
        updates.finish_update();
    });
}

/// A panic must not reach Android.
fn run(
    mut env: JNIEnv<'_>,
    data_folder: &JString<'_>,
    interaction: impl FnOnce(&UpdateInteractors),
) {
    let Ok(data_folder) = env.get_string(data_folder).map(String::from) else {
        return;
    };
    let _ = catch_unwind(AssertUnwindSafe(|| {
        interaction(updates_in(Path::new(&data_folder)));
    }));
}
