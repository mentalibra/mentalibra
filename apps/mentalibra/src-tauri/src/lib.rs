//! Entry point of the Mentalibra app (desktop and Android).

use serde::Serialize;

/// Basic information for the UI.
#[derive(Debug, Serialize)]
struct AppInfo {
    version: &'static str,
    core_version: &'static str,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        core_version: mentalibra_core::VERSION,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Local notifications: AlarmManager on Android (no Google services),
        // toast notifications on Windows. Spike #3.
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("failed to start the Mentalibra app");
}
