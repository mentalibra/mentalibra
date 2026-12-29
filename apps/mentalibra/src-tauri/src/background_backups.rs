//! What Android calls so that this phone can make backups. See `Backups.kt`.
// JNI functions are called by name and take raw pointers from Android.
#![allow(unsafe_code)]

use jni::{JNIEnv, objects::JObject, sys::jboolean};

use crate::backup_folder_system::android::install_context;

/// Lets Rust call Android. Returns whether that works from now on.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_Backups_installContext(
    env: JNIEnv<'_>,
    this: JObject<'_>,
    context: JObject<'_>,
) -> jboolean {
    jboolean::from(install_context(&env, &this, &context).is_ok())
}
