//! Einstiegspunkt der Mentalibra-App (Desktop und Android).

use serde::Serialize;

/// Grundinformationen für die Oberfläche.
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
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("Fehler beim Start der Mentalibra-App");
}
