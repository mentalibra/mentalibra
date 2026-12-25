//! What Android calls outside the app: the regular sync (ADR 0012) and changes
//! of the network. See `BackgroundSync.kt`.
// JNI functions are called by name and take raw pointers from Android.
#![allow(unsafe_code)]

use std::{
    mem,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

use jni::{
    JNIEnv,
    objects::{JObject, JString},
    sys::jboolean,
};
use mentalibra_household::setup_interactors::SetupInteractors;
use mentalibra_store::keystore_provider::KeystoreProvider;

use crate::{
    android_context::{set_missing, with_context},
    sync::{SyncedHousehold, app_identifier},
};

/// Gives the key store and the name lookup access to Android. The app itself
/// does this in Tauri; the job may run without the app.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_BackgroundSync_installContext(
    env: JNIEnv<'_>,
    _this: JObject<'_>,
    context: JObject<'_>,
) {
    let (Ok(vm), Ok(context)) = (env.get_java_vm(), env.new_global_ref(context)) else {
        return;
    };
    // SAFETY: the process keeps its virtual machine, and the reference is
    // never released. `BackgroundSync.kt` calls this at most once, and never
    // after Tauri has installed its own context.
    unsafe {
        ndk_context::initialize_android_context(
            vm.get_java_vm_pointer().cast(),
            context.as_obj().as_raw().cast(),
        );
    }
    mem::forget(context);
}

/// Makes room for the context that Tauri is about to install. It refuses to
/// replace one.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_BackgroundSync_releaseContext(
    _env: JNIEnv<'_>,
    _this: JObject<'_>,
) {
    set_missing(true);
    // SAFETY: `BackgroundSync.kt` calls this only after `installContext`.
    unsafe { ndk_context::release_android_context() };
}

/// Tauri has installed its context.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_BackgroundSync_resumeWork(
    _env: JNIEnv<'_>,
    _this: JObject<'_>,
) {
    set_missing(false);
}

/// Syncs once. Returns whether this device has a household.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_BackgroundSync_syncOnce(
    mut env: JNIEnv<'_>,
    _this: JObject<'_>,
    data_folder: JString<'_>,
) -> jboolean {
    let Ok(data_folder) = env.get_string(&data_folder).map(String::from) else {
        return jboolean::from(false);
    };
    // A panic must not reach Android. The next run tries again.
    let synced = catch_unwind(AssertUnwindSafe(|| sync_once(Path::new(&data_folder))));
    jboolean::from(synced.unwrap_or(false))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mentalibra_app_BackgroundSync_checkNetwork(
    _env: JNIEnv<'_>,
    _this: JObject<'_>,
) {
    let _ = catch_unwind(SyncedHousehold::check_network);
}

fn sync_once(data_folder: &Path) -> bool {
    with_context(|| load_household(data_folder)).sync_once()
}

/// The household of this process, loaded without its PIN if it is not yet.
pub fn load_household(data_folder: &Path) -> &'static SyncedHousehold {
    let folder = data_folder.join("household");
    let keystore = KeystoreProvider::for_this_system(&app_identifier());
    let household = SyncedHousehold::shared(&folder, keystore.clone());
    let mut setup = SetupInteractors::new(&folder, keystore, household.session.clone());
    household.load(&mut setup);
    household
}
