//! Wakes the Android app through [UnifiedPush](https://unifiedpush.org/),
//! without Google services (ADR 0007). M0 spike, issue #4.
//!
//! The phone registers with a UnifiedPush distributor app (for example ntfy
//! from F-Droid) and gets an endpoint URL. Another household device sends
//! an empty POST to that URL; the distributor wakes our app, which records
//! the time and shows a notification. The signal carries no household data.
//!
//! On platforms other than Android every command answers with an error.

use serde_json::Value;
use tauri::{
    AppHandle, Runtime,
    plugin::{Builder, TauriPlugin},
};

#[cfg(target_os = "android")]
struct Push<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
fn call<R: Runtime>(app: &AppHandle<R>, command: &str) -> Result<Value, String> {
    use tauri::Manager;
    app.state::<Push<R>>()
        .0
        .run_mobile_plugin(command, ())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
fn call<R: Runtime>(_app: &AppHandle<R>, _command: &str) -> Result<Value, String> {
    Err("UnifiedPush is only available on Android".into())
}

/// Picks a distributor (asks the user if there are several) and registers.
/// The endpoint arrives asynchronously; read it with `status`.
#[tauri::command]
async fn register<R: Runtime>(app: AppHandle<R>) -> Result<Value, String> {
    call(&app, "register")
}

/// Distributor, endpoint, last error and the times of received wake signals.
#[tauri::command]
async fn status<R: Runtime>(app: AppHandle<R>) -> Result<Value, String> {
    call(&app, "status")
}

/// Removes the registration.
#[tauri::command]
async fn unregister<R: Runtime>(app: AppHandle<R>) -> Result<Value, String> {
    call(&app, "unregister")
}

/// The plugin, to be added with `tauri::Builder::plugin`.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("unifiedpush")
        .invoke_handler(tauri::generate_handler![register, status, unregister])
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                let handle = _api.register_android_plugin("org.mentalibra.push", "PushPlugin")?;
                _app.manage(Push(handle));
            }
            Ok(())
        })
        .build()
}
